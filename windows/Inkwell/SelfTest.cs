using System.Diagnostics;
using System.Windows.Threading;

namespace Inkwell;

/// <summary>Checks on a real desktop that another app's selection can be read and replaced.</summary>
internal static class SelfTest
{
    private const string Sample = "i has two cat";

    public static int TestWindow(string file)
    {
        var box = new TextBox { Text = Sample, AcceptsReturn = true };
        var window = new Window { Title = "Inkwell test", Width = 400, Height = 200, Content = box, Topmost = true };
        box.TextChanged += (_, _) => File.WriteAllText(file, box.Text);
        // Acts like a rich editor: copies HTML and records the HTML pasted back.
        DataObject.AddCopyingHandler(box, (_, e) =>
            e.DataObject.SetData(DataFormats.Html, HtmlMerge.ClipboardValue($"<b>{box.SelectedText}</b>")));
        DataObject.AddPastingHandler(box, (_, e) =>
        {
            if (e.SourceDataObject.GetData(DataFormats.Html) is string html) File.WriteAllText(file + ".html", html);
        });
        window.Loaded += (_, _) => { window.Activate(); box.Focus(); box.SelectAll(); };
        return new Application().Run(window);
    }

    public static int Run()
    {
        var file = Path.Combine(Path.GetTempPath(), $"inkwell-selftest-{Guid.NewGuid()}.txt");
        var app = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
        var code = 1;
        app.Startup += async (_, _) =>
        {
            using var child = Process.Start(Environment.ProcessPath!, ["--testwindow", file]);
            try
            {
                for (var i = 0; i < 100 && child.MainWindowHandle == IntPtr.Zero; i++) { await Task.Delay(100); child.Refresh(); }
                Native.SetForegroundWindow(child.MainWindowHandle);
                await Task.Delay(1500);

                Selection.Copy("keep me");
                var context = await Selection.Capture();
                Check(context?.Text == Sample, $"read selection (got '{context?.Text}')");
                Check(await Selection.Replace(context!, "I have two cats", true), "switch back and paste");
                await Task.Delay(500);
                var text = File.Exists(file) ? File.ReadAllText(file) : "";
                Check(text == "I have two cats", $"replace selection (got '{text}')");
                Check(Clipboard.GetText() == "keep me", $"restore clipboard (got '{Clipboard.GetText()}')");

                var html = File.Exists(file + ".html") ? File.ReadAllText(file + ".html") : "";
                Check(HtmlMerge.Fragment(html) == "<b>I have two cats</b>", $"keep formatting (got '{HtmlMerge.Fragment(html)}')");

                await Selection.Undo(context!);
                await Task.Delay(500);
                Check(File.ReadAllText(file) == Sample, $"undo (got '{File.ReadAllText(file)}')");

                Native.SaveKey("selftest-value");
                Check(Native.ReadKey() == "selftest-value", "Credential Manager");
                Native.SaveKey("");
                code = 0;
            }
            catch (Exception error) { Log("FAIL " + error.Message); }
            finally
            {
                child.Kill();
                app.Shutdown();
            }
        };
        app.Run();
        return code;
    }

    private static void Check(bool passed, string name)
    {
        if (!passed) throw new InvalidOperationException(name);
        Log("ok " + name);
    }

    // A windowed app has no console, so results also go to a file for CI.
    private static void Log(string line) => File.AppendAllText("selftest.log", line + Environment.NewLine);
}
