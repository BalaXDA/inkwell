using System.Windows.Documents;

namespace Inkwell;

/// <summary>The floating panel: pick an action, preview the result, replace.</summary>
public class ActionPanel : Window
{
    private readonly App app;
    private readonly SelectionContext context;
    private readonly List<WritingAction> actions;
    private readonly StackPanel content = new() { Margin = new Thickness(14) };
    private CancellationTokenSource? cancel;
    private WritingAction? active;
    private (string System, string Input) last;
    private string result = "";
    private int option;
    private bool done, showChanges = true, closing;

    public ActionPanel(App app, SelectionContext context, List<WritingAction> actions)
    {
        this.app = app;
        this.context = context;
        this.actions = actions;
        Title = "Inkwell";
        Icon = Ui.Icon();
        Width = 500;
        SizeToContent = SizeToContent.Height;
        WindowStyle = WindowStyle.ToolWindow;
        ResizeMode = ResizeMode.NoResize;
        Topmost = true;
        ShowInTaskbar = false;
        Background = Brushes.White;
        Content = content;
        PreviewKeyDown += OnKey;
        Closing += (_, _) => { closing = true; cancel?.Cancel(); };
        Deactivated += (_, _) => { if (!closing && active is null) Close(); };
        ShowChoices();
    }

    private string Final()
    {
        var options = Options();
        return option < options.Count ? options[option] : result;
    }

    private List<string> Options() => active?.Id == Actions.Options ? Prompts.ParseOptions(result) : [];

    private void ShowChoices()
    {
        content.Children.Clear();
        var snippet = string.Join(' ', context.Text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries));
        content.Children.Add(Ui.Text(snippet.Length > 90 ? snippet[..90] + "…" : snippet, 12, Ui.Muted));
        var chips = new WrapPanel { Margin = new Thickness(0, 6, 0, 4) };
        foreach (var action in actions)
            chips.Children.Add(Ui.Button(action.Name, () => Run(action), action.Kind == ActionKind.Inline ? Ui.Soft : Ui.Grey));
        content.Children.Add(chips);

        var custom = new TextBox { Padding = new Thickness(6), ToolTip = "Tell AI what to change, then press Enter" };
        custom.KeyDown += (_, e) =>
        {
            if (e.Key == Key.Enter && custom.Text.Trim().Length > 0)
                Run(new WritingAction("custom", "Custom", custom.Text.Trim(), ActionKind.Inline));
        };
        var language = new ComboBox { ItemsSource = new[] { "Translate…" }.Concat(Actions.Languages).ToList(), SelectedIndex = 0, Width = 130, Margin = new Thickness(8, 0, 0, 0), VerticalContentAlignment = VerticalAlignment.Center };
        language.ToolTip = "Translate to another language";
        language.SelectionChanged += (_, _) =>
        {
            if (language.SelectedIndex > 0) Run(Actions.Translate((string)language.SelectedItem));
        };
        var row = new DockPanel();
        DockPanel.SetDock(language, Dock.Right);
        row.Children.Add(language);
        row.Children.Add(custom);
        content.Children.Add(Ui.Text("Tell AI what to change:", 11, Ui.Muted));
        content.Children.Add(row);
        Loaded += (_, _) => custom.Focus();
    }

    public void Run(WritingAction action)
    {
        if (action.Kind == ActionKind.Summary)
        {
            Close();
            app.OpenSummary(action, context.Text);
            return;
        }
        if (action.Id == Actions.TranslateId)
        {
            app.Settings.Language = action.Name["Translate to ".Length..];
            app.Save();
        }
        active = action;
        var tone = app.Settings.Tones.FirstOrDefault(t => t.Process.Equals(context.Process, StringComparison.OrdinalIgnoreCase))?.Tone;
        Generate(Prompts.System(app.Settings.Words(), tone, action), Prompts.InlineInput(action.Instruction, context.Text));
    }

    private async void Generate(string system, string input)
    {
        cancel?.Cancel();
        var source = cancel = new CancellationTokenSource();
        last = (system, input);
        result = "";
        option = 0;
        done = false;

        var output = Ui.Text("Waiting for a reply…", 13.5);
        ShowResult(output, Ui.Button("Stop", Close));
        try
        {
            await foreach (var item in app.Provider().Stream(new LlmRequest(input, system, Store: false), source.Token))
            {
                if (source.IsCancellationRequested) return;
                if (item.Done) done = true;
                else output.Text = result += item.Text;
            }
            if (source.IsCancellationRequested) return;
            if (!done) throw ProviderException.Incomplete();
            app.Remember(active!.Name, context.Text, result);
            ShowDone();
        }
        catch (Exception error)
        {
            if (source.IsCancellationRequested) return;
            done = false;
            ShowResult(Ui.Text(error.Message, 13, Brushes.Firebrick),
                Ui.Button("Retry", () => Generate(last.System, last.Input), Ui.Accent, Brushes.White),
                Ui.Button("Settings", () => { Close(); app.ShowSettings(); }),
                Ui.Button("Close", Close));
        }
    }

    private void ShowResult(UIElement body, params UIElement[] buttons)
    {
        content.Children.Clear();
        content.Children.Add(Ui.Text(active?.Name ?? "", 13, Ui.Accent, true));
        content.Children.Add(new ScrollViewer
        {
            Content = body, Height = 220, VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            Margin = new Thickness(0, 4, 0, 8)
        });
        var row = new WrapPanel();
        foreach (var button in buttons) row.Children.Add(button);
        content.Children.Add(row);
    }

    private void ShowDone()
    {
        var options = Options();
        UIElement body;
        if (options.Count > 1)
        {
            var list = new StackPanel();
            for (var i = 0; i < options.Count; i++)
            {
                var index = i;
                var button = Ui.Button("", () => { option = index; ShowDone(); }, option == i ? Ui.Soft : Ui.Grey);
                button.Content = Ui.Text(options[i]);
                button.HorizontalContentAlignment = HorizontalAlignment.Left;
                list.Children.Add(button);
            }
            body = list;
        }
        else
        {
            var text = Ui.Text("", 13.5);
            if (showChanges)
            {
                foreach (var segment in TextDiff.Segments(context.Text.Replace("\r\n", "\n"), result))
                {
                    var run = new Run(segment.Text);
                    if (segment.Kind == DiffKind.Removed)
                    {
                        run.Foreground = Brushes.Firebrick;
                        run.TextDecorations = TextDecorations.Strikethrough;
                    }
                    else if (segment.Kind == DiffKind.Added) run.Foreground = Brushes.Green;
                    text.Inlines.Add(run);
                }
            }
            else text.Text = result;
            body = text;
        }

        var refine = new TextBox { Padding = new Thickness(5), Margin = new Thickness(0, 0, 0, 8) };
        refine.KeyDown += (_, e) =>
        {
            if (e.Key != Key.Enter) return;
            e.Handled = true;
            if (refine.Text.Trim().Length == 0) { Replace(); return; }
            var current = Final();
            var change = refine.Text.Trim();
            active = new WritingAction("refine", "Refined", change, ActionKind.Inline);
            Generate(last.System, Prompts.InlineInput(change, current));
        };

        var buttons = new List<UIElement>
        {
            Ui.Button("Replace ↵", Replace, Ui.Accent, Brushes.White),
            Ui.Button("Copy", () => Selection.Copy(Final())),
            Ui.Button("Retry", () => Generate(last.System, last.Input)),
            Ui.Button("Explain", () => { var after = Final(); Close(); app.Explain(context.Text, after); }),
            Ui.Button("Close", Close)
        };
        if (options.Count < 2)
            buttons.Insert(3, Ui.Button(showChanges ? "Hide changes" : "Show changes", () => { showChanges = !showChanges; ShowDone(); }));
        ShowResult(body, [.. buttons]);
        content.Children.Insert(2, Ui.Column(Ui.Text("Refine (shorter, less formal…):", 11, Ui.Muted), refine));
        refine.Focus();
    }

    private async void Replace()
    {
        if (!done) return;
        var text = Final();
        Close();
        if (await Selection.Replace(context, text, app.Settings.KeepFormatting))
            app.LastReplaced = context;
        else
            System.Windows.MessageBox.Show(
                "Inkwell couldn't switch back to that app. The result is on your clipboard.", "Inkwell");
    }

    private void OnKey(object sender, KeyEventArgs e)
    {
        if (e.Key == Key.Escape) Close();
    }

    /// <summary>Shows a finished result without calling a model, for screenshots.</summary>
    public void Preview(string actionId, string text)
    {
        active = actions.First(action => action.Id == actionId);
        result = text;
        done = true;
        ShowDone();
    }
}
