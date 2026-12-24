using System.Diagnostics;
using System.Net.Http;
using System.Text.Json.Nodes;
using Forms = System.Windows.Forms;

namespace Inkwell;

/// <summary>Tray icon, shortcuts and windows.</summary>
public class App : Application
{
    private const string Releases = "https://api.github.com/repos/BalaXDA/inkwell/releases/latest";
    private readonly string folder;
    private Native.Hotkeys? hotkeys;
    private Forms.NotifyIcon? tray;
    private ActionPanel? panel;
    private SettingsWindow? settingsWindow;
    private bool capturing;
    private string? updatePage;
    private System.Windows.Threading.DispatcherTimer? updateTimer;

    private Forms.ToolStripItem? undo;
    private SelectionContext? lastReplaced;

    public SelectionContext? LastReplaced
    {
        get => lastReplaced;
        set { lastReplaced = value; if (undo is not null) undo.Enabled = value is not null; }
    }

    public Settings Settings { get; }
    public List<HistoryEntry> History { get; }

    public App(string? dataFolder = null)
    {
        folder = dataFolder ?? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "Inkwell");
        Settings = JsonFile.Load<Settings>(Path.Combine(folder, "settings.json"));
        History = JsonFile.Load<List<HistoryEntry>>(Path.Combine(folder, "history.json"));
        ShutdownMode = ShutdownMode.OnExplicitShutdown;
    }

    [STAThread]
    public static int Main(string[] args)
    {
        if (args.Length > 1 && args[0] == "--screenshots") return Screenshots.Run(args[1]);
        if (args.Length > 1 && args[0] == "--testwindow") return SelfTest.TestWindow(args[1]);
        if (args.Length > 0 && args[0] == "--selftest") return SelfTest.Run();

        using var mutex = new Mutex(true, "Inkwell.SingleInstance", out var first);
        if (!first) return 0;
        var app = new App();
        app.Startup += (_, _) => app.Start();
        return app.Run();
    }

    private void Start()
    {
        DispatcherUnhandledException += (_, e) =>
        {
            System.Windows.MessageBox.Show(e.Exception.Message, "Inkwell");
            e.Handled = true;
        };
        var menu = new Forms.ContextMenuStrip();
        menu.Items.Add("Open Chat", null, (_, _) => OpenChat("Inkwell Chat", Prompts.ChatSystem));
        undo = menu.Items.Add("Undo Last Replacement", null, async (_, _) =>
        {
            if (LastReplaced is not { } context) return;
            LastReplaced = null;
            await Selection.Undo(context);
        });
        undo.Enabled = false;
        menu.Items.Add("Settings…", null, (_, _) => ShowSettings());
        menu.Items.Add("About Inkwell", null, (_, _) => { ShowSettings(); settingsWindow!.ShowAbout(); });
        menu.Items.Add("Check for Updates…", null, (_, _) => CheckForUpdates());
        menu.Items.Add("Quit Inkwell", null, (_, _) => { hotkeys?.Dispose(); tray!.Visible = false; Shutdown(); });
        using var icon = typeof(App).Assembly.GetManifestResourceStream("app.ico")!;
        tray = new Forms.NotifyIcon { Icon = new System.Drawing.Icon(icon), Text = "Inkwell", ContextMenuStrip = menu, Visible = true };
        tray.DoubleClick += (_, _) => ShowSettings();
        // Only the update notification has a page to open.
        tray.BalloonTipClicked += (_, _) => { if (updatePage is not null) Open(updatePage); };
        updateTimer = new() { Interval = TimeSpan.FromHours(1) };
        updateTimer.Tick += async (_, _) => await Quietly(CheckForUpdatesIfDue());
        updateTimer.Start();
        _ = Quietly(CheckForUpdatesIfDue());

        hotkeys = new Native.Hotkeys();
        hotkeys.Pressed += OnHotkey;
        var refused = RegisterHotkeys();
        if (refused.Contains("main") || (!Settings.UseOllama && Native.ReadKey().Length == 0)) ShowSettings();
        else tray.ShowBalloonTip(3000, "Inkwell is running", "Select text and press your shortcut.", Forms.ToolTipIcon.None);
        if (!Settings.UseOllama && Native.ReadKey().Length > 0) _ = Quietly(RefreshModels());
    }

    private static async Task Quietly(Task task)
    {
        try { await task; }
        catch (Exception) { } // Offline at launch is fine; the last model is kept.
    }

    public HashSet<string> RegisterHotkeys() => hotkeys?.Register(Settings.Hotkeys) ?? [];
    public void Save() => JsonFile.Save(Path.Combine(folder, "settings.json"), Settings);

    public void Remember(string action, string original, string result)
    {
        if (!Settings.HistoryEnabled) return;
        History.Insert(0, new HistoryEntry(DateTime.Now, action, original, result));
        if (History.Count > 50) History.RemoveRange(50, History.Count - 50);
        JsonFile.Save(Path.Combine(folder, "history.json"), History);
    }

    public void ClearHistory()
    {
        History.Clear();
        File.Delete(Path.Combine(folder, "history.json"));
    }

    public ILlmProvider Provider()
    {
        if (Settings.UseOllama) return new OllamaProvider(Settings.OllamaModel);
        var key = Native.ReadKey();
        if (key.Length == 0) throw new ProviderException("No Gemini API key yet. Add one in Settings.");
        var primary = new GeminiProvider(key, Settings.Model);
        if (Settings.ModelChoice.Length > 0) return primary;
        return new FallbackProvider(primary, async () =>
        {
            await RefreshModels();
            return new GeminiProvider(key, Settings.Model);
        });
    }

    public async Task<List<string>> RefreshModels()
    {
        var models = await GeminiProvider.ListModels(Native.ReadKey());
        if (GeminiProvider.PickLite(models) is { } lite) { Settings.AutoModel = lite; Save(); }
        return models;
    }

    private async void OnHotkey(string actionId)
    {
        if (capturing) return;
        capturing = true;
        try
        {
            panel?.Close();
            var context = await Selection.Capture();
            if (context is null)
            {
                if (actionId == "main") OpenChat("Inkwell Chat", Prompts.ChatSystem);
                else System.Media.SystemSounds.Beep.Play();
                return;
            }
            var actions = Actions.All(Settings.Language, Settings.Commands);
            panel = new ActionPanel(this, context, actions);
            var mouse = Forms.Control.MousePosition;
            var area = Forms.Screen.FromPoint(mouse).WorkingArea;
            panel.Loaded += (sender, _) =>
            {
                var window = (Window)sender;
                var scale = VisualTreeHelper.GetDpi(window).DpiScaleX;
                window.Left = Math.Clamp(mouse.X / scale - 250, area.Left / scale, Math.Max(area.Left / scale, area.Right / scale - 500));
                window.Top = Math.Clamp(mouse.Y / scale + 12, area.Top / scale, Math.Max(area.Top / scale, area.Bottom / scale - 420));
                window.Activate();
            };
            panel.Show();
            if (actions.FirstOrDefault(action => action.Id == actionId) is { } direct) panel.Run(direct);
        }
        finally { capturing = false; }
    }

    private ChatWindow? OpenChat(string title, string system)
    {
        ILlmProvider provider;
        try { provider = Provider(); }
        catch (ProviderException) { ShowSettings(); return null; }
        var window = new ChatWindow(provider, system, title);
        window.Show();
        window.Activate();
        return window;
    }

    public void OpenSummary(WritingAction action, string text) =>
        OpenChat(action.Name, Prompts.SummarySystem)?.Send(Prompts.SummaryInput(action.Instruction, text), $"{action.Name} (selected text)");

    public void Explain(string original, string result) =>
        OpenChat("Explain Changes", Prompts.SummarySystem)?.Send(Prompts.ExplainInput(original, result), "Explain the changes");

    public void ShowSettings()
    {
        if (settingsWindow is null)
        {
            settingsWindow = new SettingsWindow(this);
            settingsWindow.Closed += (_, _) => settingsWindow = null;
            settingsWindow.Show();
        }
        settingsWindow.Activate();
    }

    public static void Open(string url) => Process.Start(new ProcessStartInfo(url) { UseShellExecute = true });

    public static string Version => typeof(App).Assembly.GetName().Version!.ToString(3);
    public const string Repository = "https://github.com/BalaXDA/inkwell";

    /// <summary>The newer release that has a Windows download, or null when up to date.</summary>
    public static async Task<(string Version, string Page)?> NewerRelease()
    {
        using var client = new HttpClient();
        client.DefaultRequestHeaders.UserAgent.ParseAdd("Inkwell");
        var release = JsonNode.Parse(await client.GetStringAsync(Releases))!;
        var tag = release["tag_name"]!.GetValue<string>();
        var hasWindows = release["assets"]!.AsArray().Any(a => a!["name"]!.GetValue<string>().EndsWith(".exe"));
        return hasWindows && Versions.IsNewer(tag, Version) ? (tag.TrimStart('v'), release["html_url"]!.GetValue<string>()) : null;
    }

    private async void CheckForUpdates()
    {
        try
        {
            if (await NewerRelease() is not { } release)
                System.Windows.MessageBox.Show($"Inkwell {Version} is up to date.", "Inkwell");
            else if (System.Windows.MessageBox.Show($"Inkwell {release.Version} is available. Download it?", "Inkwell", MessageBoxButton.YesNo) == MessageBoxResult.Yes)
                Open(release.Page);
        }
        catch (Exception error)
        {
            System.Windows.MessageBox.Show($"Couldn't check for updates. {error.Message}", "Inkwell");
        }
    }

    /// <summary>Once a day, shows a notification for a new version, once per version.</summary>
    private async Task CheckForUpdatesIfDue()
    {
        if (!Settings.AutoUpdateCheck || DateTime.UtcNow - Settings.LastUpdateCheck < TimeSpan.FromDays(1)) return;
        var release = await NewerRelease();
        Settings.LastUpdateCheck = DateTime.UtcNow;
        if (release is { } found && found.Version != Settings.NotifiedVersion)
        {
            Settings.NotifiedVersion = found.Version;
            updatePage = found.Page;
            tray!.ShowBalloonTip(8000, $"Inkwell {found.Version} is available", "Click to download.", Forms.ToolTipIcon.Info);
        }
        Save();
    }
}
