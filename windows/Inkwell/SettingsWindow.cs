using Microsoft.Win32;

namespace Inkwell;

/// <summary>All settings; every change is saved at once.</summary>
public class SettingsWindow : Window
{
    private const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
    private readonly App app;
    private readonly TabControl tabs = new();

    public SettingsWindow(App app)
    {
        this.app = app;
        Title = "Inkwell Settings";
        Icon = Ui.Icon();
        Width = 540;
        Height = 620;
        Background = Brushes.White;
        WindowStartupLocation = WindowStartupLocation.CenterScreen;
        Content = tabs;
        Rebuild();
    }

    private void Rebuild()
    {
        var selected = Math.Max(tabs.SelectedIndex, 0);
        tabs.Items.Clear();
        Tab("General", General());
        Tab("Actions", ActionsPage());
        Tab("Writing", Writing());
        Tab("History", History());
        Tab("About", About());
        tabs.SelectedIndex = selected;
    }

    public void ShowAbout() => tabs.SelectedIndex = tabs.Items.Count - 1;

    private void Tab(string title, StackPanel page)
    {
        page.Margin = new Thickness(16);
        tabs.Items.Add(new TabItem
        {
            Header = title,
            Content = new ScrollViewer { Content = page, VerticalScrollBarVisibility = ScrollBarVisibility.Auto }
        });
    }

    private static TextBlock Heading(string text)
    {
        var block = Ui.Text(text, 14, bold: true);
        block.Margin = new Thickness(0, 14, 0, 6);
        return block;
    }

    private TextBox Field(string value, Action<string> changed, bool tall = false)
    {
        var box = new TextBox { Text = value, Padding = new Thickness(5), Margin = new Thickness(0, 0, 0, 6) };
        if (tall) { box.TextWrapping = TextWrapping.Wrap; box.MinHeight = 60; box.AcceptsReturn = true; }
        box.TextChanged += (_, _) => { changed(box.Text); app.Save(); };
        return box;
    }

    private CheckBox Check(string label, bool value, Action<bool> changed)
    {
        var box = new CheckBox { Content = label, IsChecked = value, Margin = new Thickness(0, 4, 0, 4) };
        box.Click += (_, _) => { changed(box.IsChecked == true); app.Save(); };
        return box;
    }

    private StackPanel General()
    {
        var settings = app.Settings;
        var key = new PasswordBox { Password = Native.ReadKey(), Padding = new Thickness(5), Margin = new Thickness(0, 0, 0, 6) };
        var status = Ui.Text("", 12, Ui.Muted);

        var model = new ComboBox { Margin = new Thickness(0, 0, 0, 6) };
        void Fill(IEnumerable<string> names)
        {
            var list = new List<string> { $"Auto ({settings.AutoModel})" };
            list.AddRange(names);
            if (settings.ModelChoice.Length > 0 && !list.Contains(settings.ModelChoice)) list.Add(settings.ModelChoice);
            model.ItemsSource = list;
            model.SelectedIndex = settings.ModelChoice.Length == 0 ? 0 : list.IndexOf(settings.ModelChoice);
        }
        Fill([]);
        model.DropDownClosed += (_, _) =>
        {
            settings.ModelChoice = model.SelectedIndex <= 0 ? "" : (string)model.SelectedItem;
            app.Save();
        };
        async void Refresh()
        {
            status.Text = "Fetching models…";
            try { Fill(await app.RefreshModels()); status.Text = ""; }
            catch (Exception error) { status.Text = error.Message; }
        }
        if (Native.ReadKey().Length > 0) Refresh();

        var local = new ComboBox { Margin = new Thickness(0, 0, 0, 6), Text = settings.OllamaModel, ItemsSource = new[] { settings.OllamaModel }, SelectedIndex = 0 };
        var localStatus = Ui.Text("", 12, Ui.Muted);
        local.DropDownClosed += (_, _) => { settings.OllamaModel = local.SelectedItem as string ?? ""; app.Save(); };
        async void RefreshLocal()
        {
            try
            {
                var names = await OllamaProvider.InstalledModels();
                if (!names.Contains(settings.OllamaModel)) settings.OllamaModel = names.FirstOrDefault() ?? "";
                local.ItemsSource = names;
                local.SelectedItem = settings.OllamaModel;
                localStatus.Text = names.Count == 0 ? "No models yet. Run: ollama pull llama3.2" : "";
                app.Save();
            }
            catch (Exception) { localStatus.Text = "Ollama isn't running."; }
        }
        if (settings.UseOllama) RefreshLocal();

        using var run = Registry.CurrentUser.OpenSubKey(RunKey);
        return Ui.Column(
            Heading("Google Gemini API key"), key,
            Ui.Row(Ui.Button("Save key", () =>
            {
                Native.SaveKey(key.Password);
                status.Text = "Saved in Windows Credential Manager.";
                Refresh();
            }), Ui.Button("Get a key", () => App.Open("https://aistudio.google.com/apikey"))),
            Ui.Text("Model"), model, Ui.Row(Ui.Button("Refresh models", Refresh)), status,
            Heading("Run on this PC"),
            Check("Use Ollama instead of Gemini", settings.UseOllama, value => { settings.UseOllama = value; if (value) RefreshLocal(); }),
            local, Ui.Row(Ui.Button("Refresh", RefreshLocal), Ui.Button("Get Ollama", () => App.Open("https://ollama.com/download"))), localStatus,
            Heading("General"),
            Ui.Text("Shortcut to open Inkwell"), Ui.Row(Recorder("main")),
            Check("Start when I sign in", run?.GetValue("Inkwell") is not null, value =>
            {
                using var writable = Registry.CurrentUser.CreateSubKey(RunKey);
                if (value) writable.SetValue("Inkwell", $"\"{Environment.ProcessPath}\"");
                else writable.DeleteValue("Inkwell", false);
            }));
    }

    private Button Recorder(string action)
    {
        var settings = app.Settings;
        var button = Ui.Button(settings.Hotkeys.TryGetValue(action, out var current) ? Describe(current) : "Set", () => { });
        var recording = false;
        button.Click += (_, _) => { recording = true; button.Content = "Press keys… (Esc cancels)"; };
        button.PreviewKeyDown += (_, e) =>
        {
            if (!recording) return;
            e.Handled = true;
            var pressed = e.Key == Key.System ? e.SystemKey : e.Key;
            if (pressed == Key.Escape) { Rebuild(); return; }
            if (pressed is Key.LeftCtrl or Key.RightCtrl or Key.LeftAlt or Key.RightAlt or Key.LeftShift or Key.RightShift or Key.LWin or Key.RWin) return;
            var mods = Keyboard.Modifiers;
            var flags = (mods.HasFlag(ModifierKeys.Control) ? Mod.Control : 0) | (mods.HasFlag(ModifierKeys.Alt) ? Mod.Alt : 0)
                | (mods.HasFlag(ModifierKeys.Shift) ? Mod.Shift : 0) | (mods.HasFlag(ModifierKeys.Windows) ? Mod.Win : 0);
            if ((flags & ~Mod.Shift) == 0) return;
            recording = false;
            var previous = new Dictionary<string, Hotkey>(settings.Hotkeys);
            settings.Hotkeys[action] = new Hotkey(flags, (uint)KeyInterop.VirtualKeyFromKey(pressed));
            if (app.RegisterHotkeys().Contains(action))
            {
                settings.Hotkeys = previous;
                app.RegisterHotkeys();
                System.Windows.MessageBox.Show("That shortcut is already taken. Try another.", "Inkwell");
            }
            app.Save();
            Rebuild();
        };
        return button;
    }

    private static string Describe(Hotkey hotkey)
    {
        var parts = new List<string>();
        if ((hotkey.Modifiers & Mod.Control) != 0) parts.Add("Ctrl");
        if ((hotkey.Modifiers & Mod.Alt) != 0) parts.Add("Alt");
        if ((hotkey.Modifiers & Mod.Shift) != 0) parts.Add("Shift");
        if ((hotkey.Modifiers & Mod.Win) != 0) parts.Add("Win");
        parts.Add(KeyInterop.KeyFromVirtualKey((int)hotkey.Key).ToString());
        return string.Join("+", parts);
    }

    private StackPanel ActionsPage()
    {
        var settings = app.Settings;
        var page = Ui.Column(Heading("Shortcuts"), Ui.Text("Run an action directly on the selected text.", 12, Ui.Muted));
        foreach (var action in Actions.All(settings.Language, settings.Commands))
        {
            var label = Ui.Text(action.Name);
            label.Width = 220;
            var row = Ui.Row(label, Recorder(action.Id));
            if (settings.Hotkeys.ContainsKey(action.Id))
                row.Children.Add(Ui.Button("✕", () => { settings.Hotkeys.Remove(action.Id); app.RegisterHotkeys(); app.Save(); Rebuild(); }));
            page.Children.Add(row);
        }

        page.Children.Add(Heading("Custom commands"));
        foreach (var command in settings.Commands.ToList())
        {
            var label = Ui.Text($"{command.Name}: {command.Instruction}");
            label.Width = 390;
            page.Children.Add(Ui.Row(label, Ui.Button("Delete", () =>
            {
                settings.Commands.Remove(command);
                settings.Hotkeys.Remove(command.Id);
                app.RegisterHotkeys();
                app.Save();
                Rebuild();
            })));
        }
        var name = new TextBox { Padding = new Thickness(5), Margin = new Thickness(0, 0, 0, 6) };
        var instruction = new TextBox { Padding = new Thickness(5), Margin = new Thickness(0, 0, 0, 6) };
        var window = new CheckBox { Content = "Open the result in a window instead of replacing", Margin = new Thickness(0, 0, 0, 6) };
        page.Children.Add(Ui.Column(Ui.Text("Name"), name, Ui.Text("Instruction"), instruction, window,
            Ui.Row(Ui.Button("Add command", () =>
            {
                if (name.Text.Trim().Length == 0 || instruction.Text.Trim().Length == 0) return;
                settings.Commands.Add(new WritingAction(Guid.NewGuid().ToString(), name.Text.Trim(), instruction.Text.Trim(),
                    window.IsChecked == true ? ActionKind.Summary : ActionKind.Inline));
                app.Save();
                Rebuild();
            }))));
        return page;
    }

    private StackPanel Writing()
    {
        var settings = app.Settings;
        var language = new ComboBox { ItemsSource = Actions.Languages, SelectedItem = settings.Language };
        language.SelectionChanged += (_, _) => { settings.Language = (string)language.SelectedItem; app.Save(); };
        var page = Ui.Column(Heading("Translate to"), language,
            Heading("Formatting"),
            Check("Keep bold, italics and links", settings.KeepFormatting, value => settings.KeepFormatting = value),
            Heading("Personal dictionary"), Ui.Text("Names and terms, separated by commas.", 12, Ui.Muted),
            Field(settings.Dictionary, value => settings.Dictionary = value, true),
            Heading("Tone per app"));
        for (var i = 0; i < settings.Tones.Count; i++)
        {
            var index = i;
            var tone = settings.Tones[i];
            var label = Ui.Text(tone.Process);
            label.Width = 130;
            var box = Field(tone.Tone, value => settings.Tones[index] = tone with { Tone = value });
            box.Width = 260;
            page.Children.Add(Ui.Row(label, box, Ui.Button("✕", () => { settings.Tones.RemoveAt(index); app.Save(); Rebuild(); })));
        }
        var apps = new ComboBox
        {
            ItemsSource = System.Diagnostics.Process.GetProcesses()
                .Where(p => p.MainWindowHandle != IntPtr.Zero && p.Id != Environment.ProcessId)
                .Select(p => p.ProcessName).Distinct().OrderBy(n => n).ToList()
        };
        apps.SelectionChanged += (_, _) =>
        {
            if (apps.SelectedItem is not string process || settings.Tones.Any(t => t.Process == process)) return;
            settings.Tones.Add(new AppTone(process, ""));
            app.Save();
            Dispatcher.BeginInvoke(Rebuild);
        };
        page.Children.Add(Ui.Text("Add a running app"));
        page.Children.Add(apps);
        return page;
    }

    private StackPanel About()
    {
        var status = Ui.Text("", 12, Ui.Muted);
        var download = Ui.Button("Download", () => { }, Ui.Accent, Brushes.White);
        download.Visibility = Visibility.Collapsed;
        var page = "";
        download.Click += (_, _) => App.Open(page);
        var check = Ui.Button("Check for Updates", async () =>
        {
            status.Text = "Checking…";
            download.Visibility = Visibility.Collapsed;
            try
            {
                if (await App.NewerRelease() is { } release)
                {
                    status.Text = $"Version {release.Version} is available.";
                    page = release.Page;
                    download.Visibility = Visibility.Visible;
                }
                else status.Text = "You're up to date.";
            }
            catch (Exception error) { status.Text = $"Couldn't check: {error.Message}"; }
        });
        var logo = new System.Windows.Controls.Image { Source = Ui.Logo(), Width = 64, Height = 64, Margin = new Thickness(0, 0, 14, 0) };
        return Ui.Column(
            Ui.Row(logo, Ui.Column(Ui.Text("Inkwell", 20, bold: true), Ui.Text($"Version {App.Version}", 13, Ui.Muted), Ui.Text("AI writing help in any app.", 13, Ui.Muted))),
            Heading("Updates"), Ui.Row(check, download), status,
            Check("Check automatically once a day", app.Settings.AutoUpdateCheck, value => app.Settings.AutoUpdateCheck = value),
            Heading("Links"),
            Ui.Row(Ui.Button("GitHub", () => App.Open(App.Repository)),
                Ui.Button("Release notes", () => App.Open(App.Repository + "/releases")),
                Ui.Button("Report a problem", () => App.Open(App.Repository + "/issues/new"))),
            Heading("Privacy and license"),
            Ui.Text("No telemetry. Text goes to your chosen model only when you ask. The update check asks GitHub for the latest version and sends none of your text."),
            Ui.Text("MIT License · © 2026 BalaXDA", 12, Ui.Muted));
    }

    private StackPanel History()
    {
        var page = Ui.Column(
            Check("Save recent results on this PC", app.Settings.HistoryEnabled, value => app.Settings.HistoryEnabled = value),
            Ui.Row(Ui.Button("Clear history", () => { app.ClearHistory(); Rebuild(); })));
        foreach (var entry in app.History)
        {
            page.Children.Add(Ui.Text($"{entry.Action} · {entry.Date:g}", 11, Ui.Muted));
            page.Children.Add(Ui.Text(entry.Result.Length > 200 ? entry.Result[..200] + "…" : entry.Result));
            page.Children.Add(Ui.Row(Ui.Button("Copy", () => Selection.Copy(entry.Result))));
        }
        return page;
    }
}
