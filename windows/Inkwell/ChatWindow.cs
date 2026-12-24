namespace Inkwell;

/// <summary>Quick chat and summaries. The conversation is forgotten on close.</summary>
public class ChatWindow : Window
{
    private readonly ILlmProvider provider;
    private readonly string system;
    private readonly StackPanel messages = new() { Margin = new Thickness(14) };
    private readonly ScrollViewer scroll = new() { VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
    private readonly TextBox input = new() { Padding = new Thickness(6), TextWrapping = TextWrapping.Wrap, MaxHeight = 100 };
    private readonly CancellationTokenSource cancel = new();
    private string? previous;
    private bool busy;

    public ChatWindow(ILlmProvider provider, string system, string title)
    {
        this.provider = provider;
        this.system = system;
        Title = title;
        Icon = Ui.Icon();
        Width = 540;
        Height = 520;
        Background = Brushes.White;
        WindowStartupLocation = WindowStartupLocation.CenterScreen;

        scroll.Content = messages;
        var send = Ui.Button("Send", () => Send(input.Text), Ui.Accent, Brushes.White);
        send.Margin = new Thickness(8, 0, 0, 0);
        var bar = new DockPanel { Margin = new Thickness(10) };
        DockPanel.SetDock(send, Dock.Right);
        bar.Children.Add(send);
        bar.Children.Add(input);
        var root = new DockPanel();
        DockPanel.SetDock(bar, Dock.Bottom);
        root.Children.Add(bar);
        root.Children.Add(scroll);
        Content = root;

        input.KeyDown += (_, e) => { if (e.Key == Key.Enter) Send(input.Text); };
        Loaded += (_, _) => input.Focus();
        Closed += (_, _) => cancel.Cancel();
    }

    private static TextBox Bubble(Brush background) => new()
    {
        IsReadOnly = true, TextWrapping = TextWrapping.Wrap, BorderThickness = new Thickness(0),
        Background = background, Padding = new Thickness(8), Margin = new Thickness(0, 0, 0, 10), FontSize = 13.5
    };

    public async void Send(string text, string? shown = null)
    {
        if (busy || text.Trim().Length == 0) return;
        busy = true;
        input.Clear();
        var question = Bubble(Ui.Soft);
        question.Text = shown ?? text.Trim();
        question.HorizontalAlignment = HorizontalAlignment.Right;
        var answer = new System.Windows.Controls.RichTextBox
        {
            IsReadOnly = true, BorderThickness = new Thickness(0), Margin = new Thickness(0, 0, 0, 10), Document = Markdown.Render("…")
        };
        messages.Children.Add(question);
        messages.Children.Add(answer);

        var reply = "";
        try
        {
            string? id = null;
            await foreach (var item in provider.Stream(new LlmRequest(text, system, previous), cancel.Token))
            {
                if (item.Done) id = item.Id;
                else answer.Document = Markdown.Render(reply += item.Text);
                scroll.ScrollToEnd();
            }
            previous = id ?? previous;
        }
        catch (OperationCanceledException) { }
        catch (Exception error)
        {
            answer.Document = Markdown.Render((reply.Length > 0 ? reply + "\n\n" : "") + "⚠ " + error.Message);
            input.Text = shown is null ? text : "";
        }
        busy = false;
    }
}
