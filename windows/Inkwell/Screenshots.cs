using System.Windows.Media.Imaging;
using System.Windows.Threading;

namespace Inkwell;

/// <summary>Draws the app's screens with sample text into PNG files.</summary>
internal static class Screenshots
{
    private class Sample : ILlmProvider
    {
        public async IAsyncEnumerable<LlmEvent> Stream(LlmRequest request, [System.Runtime.CompilerServices.EnumeratorCancellation] CancellationToken cancel = default)
        {
            await Task.Yield();
            yield return new LlmEvent("**The launch moved to Friday** so the team can finish testing.\n\n- Design is approved\n- Two bugs are still open\n- Priya will send the release notes on Thursday");
            yield return new LlmEvent("", true, "sample");
        }
    }

    public static int Run(string folder)
    {
        Directory.CreateDirectory(folder);
        var data = Path.Combine(Path.GetTempPath(), $"inkwell-shots-{Guid.NewGuid()}");
        var app = new App(data);
        app.Startup += async (_, _) =>
        {
            const string original = "Hi team, i has finished the report and will sends it tomorow morning.";
            var context = new SelectionContext(IntPtr.Zero, "notepad", original);
            var actions = Actions.All("Spanish", []);

            await Save(new ActionPanel(app, context, actions), folder, "action-bar");
            var changes = new ActionPanel(app, context, actions);
            changes.Preview(Actions.Proofread, "Hi team, I have finished the report and will send it tomorrow morning.");
            await Save(changes, folder, "show-changes");
            var options = new ActionPanel(app, context, actions);
            options.Preview(Actions.Options, "Hi team, I've finished the report and will send it tomorrow morning.\n---\nHello all, the report is complete. You'll have it first thing tomorrow.\n---\nTeam, the report is done and coming your way tomorrow morning.");
            await Save(options, folder, "options");
            var chat = new ChatWindow(new Sample(), "", "Summarize") { Height = 340 };
            chat.Send("Summarize", "Summarize (selected text)");
            await Save(chat, folder, "summary");
            await Save(new SettingsWindow(app), folder, "settings");
            var about = new SettingsWindow(app);
            about.ShowAbout();
            await Save(about, folder, "about");
            app.Shutdown();
        };
        return app.Run();
    }

    private static async Task Save(Window window, string folder, string name)
    {
        window.Show();
        await Task.Delay(700);
        var root = (FrameworkElement)window.Content;
        var width = (int)Math.Ceiling(root.ActualWidth + root.Margin.Left + root.Margin.Right);
        var height = (int)Math.Ceiling(root.ActualHeight + root.Margin.Top + root.Margin.Bottom);
        var visual = new DrawingVisual();
        using (var drawing = visual.RenderOpen())
        {
            drawing.DrawRectangle(Brushes.White, null, new Rect(0, 0, width, height));
            drawing.DrawRectangle(new VisualBrush(root) { Stretch = Stretch.None }, null,
                new Rect(root.Margin.Left, root.Margin.Top, root.ActualWidth, root.ActualHeight));
        }
        var bitmap = new RenderTargetBitmap(width * 2, height * 2, 192, 192, PixelFormats.Pbgra32);
        bitmap.Render(visual);
        var encoder = new PngBitmapEncoder();
        encoder.Frames.Add(BitmapFrame.Create(bitmap));
        using (var file = File.Create(Path.Combine(folder, name + ".png"))) encoder.Save(file);
        window.Close();
    }
}
