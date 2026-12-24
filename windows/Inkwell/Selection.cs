using System.Diagnostics;
using System.Windows.Automation;
using System.Windows.Automation.Text;

namespace Inkwell;

public record SelectionContext(IntPtr Window, string Process, string Text);

/// <summary>Reads and replaces selected text in other apps.</summary>
public static class Selection
{
    // Ctrl+C interrupts the running program in these when nothing is selected.
    private static readonly string[] Terminals = ["windowsterminal", "cmd", "powershell", "pwsh", "conhost", "mintty", "wezterm-gui", "alacritty"];

    public static async Task<SelectionContext?> Capture()
    {
        var window = Native.GetForegroundWindow();
        Native.GetWindowThreadProcessId(window, out var pid);
        if (pid == Environment.ProcessId) return null;
        var process = "";
        try { process = System.Diagnostics.Process.GetProcessById((int)pid).ProcessName.ToLowerInvariant(); }
        catch (ArgumentException) { }

        var text = await ReadWithAutomation();
        if (string.IsNullOrWhiteSpace(text) && !Terminals.Contains(process)) text = await ReadWithCopy();
        return string.IsNullOrWhiteSpace(text) ? null : new SelectionContext(window, process, text);
    }

    private static async Task<string?> ReadWithAutomation()
    {
        var read = Task.Run(() =>
        {
            try
            {
                var element = AutomationElement.FocusedElement;
                if (element?.TryGetCurrentPattern(TextPattern.Pattern, out var pattern) != true) return null;
                return string.Concat(((TextPattern)pattern).GetSelection().Select((TextPatternRange range) => range.GetText(-1)));
            }
            catch (Exception) { return null; } // Providers in other apps can throw anything.
        });
        // A hung app must not hang the shortcut.
        return await Task.WhenAny(read, Task.Delay(700)) == read ? await read : null;
    }

    private static Task<string?> ReadWithCopy() =>
        CopySelection(() => Clipboard.ContainsText() ? Clipboard.GetText() : null);

    /// <summary>Presses Ctrl+C, reads the clipboard, then restores it.</summary>
    private static async Task<string?> CopySelection(Func<string?> read)
    {
        await Native.ModifiersReleased();
        var saved = Snapshot();
        var sequence = Native.GetClipboardSequenceNumber();
        Native.SendCtrl('C');
        for (var i = 0; i < 20 && Native.GetClipboardSequenceNumber() == sequence; i++) await Task.Delay(20);
        if (Native.GetClipboardSequenceNumber() == sequence) return null;
        await Task.Delay(30);
        var text = Retry(read);
        Restore(saved);
        return text;
    }

    /// <summary>Pastes over the selection. On failure the text is left on the clipboard.</summary>
    public static async Task<bool> Replace(SelectionContext context, string text, bool keepFormatting)
    {
        await Native.ModifiersReleased();
        Native.SetForegroundWindow(context.Window);
        await Task.Delay(150);
        if (Native.GetForegroundWindow() != context.Window)
        {
            Copy(text);
            return false;
        }
        var plain = text.Replace("\r\n", "\n").Replace("\n", "\r\n");
        var html = keepFormatting && !Terminals.Contains(context.Process) ? await Formatted(context, text) : null;
        var saved = Snapshot();
        if (html is null) Copy(plain);
        else
        {
            var data = new DataObject();
            data.SetData(DataFormats.UnicodeText, plain);
            data.SetData(DataFormats.Html, html);
            Retry<object?>(() => { Clipboard.SetDataObject(data, true); return null; });
        }
        Native.SendCtrl('V');
        // Give the app time to read the clipboard before restoring it.
        await Task.Delay(500);
        Restore(saved);
        return true;
    }

    /// <summary>The new text with the selection's formatting, if it has any.</summary>
    private static async Task<string?> Formatted(SelectionContext context, string text)
    {
        var copied = await CopySelection(() => Clipboard.ContainsData(DataFormats.Html) ? Clipboard.GetData(DataFormats.Html) as string : null);
        if (copied is null || HtmlMerge.Fragment(copied) is not { } fragment) return null;
        return HtmlMerge.Apply(fragment, context.Text, text) is { } merged ? HtmlMerge.ClipboardValue(merged) : null;
    }

    /// <summary>Undoes the last edit in the app, which is the replacement unless more was typed.</summary>
    public static async Task Undo(SelectionContext context)
    {
        Native.SetForegroundWindow(context.Window);
        await Task.Delay(200);
        if (Native.GetForegroundWindow() == context.Window) Native.SendCtrl('Z');
    }

    public static void Copy(string text) => Retry<object?>(() => { Clipboard.SetDataObject(text, true); return null; });

    private static DataObject? Snapshot() => Retry(() =>
    {
        var current = Clipboard.GetDataObject();
        if (current is null) return null;
        var copy = new DataObject();
        foreach (var format in current.GetFormats(false))
        {
            try { if (current.GetData(format, false) is { } data) copy.SetData(format, data); }
            catch (Exception) { } // Some formats can't be read back.
        }
        return copy.GetFormats().Length > 0 ? copy : null;
    });

    private static void Restore(DataObject? saved) => Retry<object?>(() =>
    {
        if (saved is null) Clipboard.Clear();
        else Clipboard.SetDataObject(saved, true);
        return null;
    });

    /// <summary>The clipboard is often briefly locked by another process.</summary>
    private static T? Retry<T>(Func<T?> operation)
    {
        for (var attempt = 0; attempt < 8; attempt++)
        {
            try { return operation(); }
            catch (System.Runtime.InteropServices.ExternalException) { Thread.Sleep(25); }
        }
        return default;
    }
}
