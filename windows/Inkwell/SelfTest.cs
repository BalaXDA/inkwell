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
                Check(await Selection.Replace(context!, "I have two cats"), "switch back and paste");
                await Task.Delay(500);
                var text = File.Exists(file) ? File.ReadAllText(file) : "";
                Check(text == "I have two cats", $"replace selection (got '{text}')");
                Check(Clipboard.GetText() == "keep me", $"restore clipboard (got '{Clipboard.GetText()}')");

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
