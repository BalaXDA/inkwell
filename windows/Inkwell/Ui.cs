namespace Inkwell;

/// <summary>Small helpers for building windows in code.</summary>
internal static class Ui
{
    public static readonly Brush Accent = Solid(79, 70, 229);
    public static readonly Brush Soft = Solid(235, 234, 252);
    public static readonly Brush Grey = Solid(238, 238, 240);
    public static readonly Brush Muted = Solid(110, 110, 118);

    private static SolidColorBrush Solid(byte r, byte g, byte b) => new(Color.FromRgb(r, g, b));

    public static TextBlock Text(string text, double size = 13, Brush? color = null, bool bold = false) => new()
    {
        Text = text, FontSize = size, TextWrapping = TextWrapping.Wrap, Foreground = color ?? Brushes.Black,
        FontWeight = bold ? FontWeights.SemiBold : FontWeights.Normal, Margin = new Thickness(0, 2, 0, 2)
    };

    public static Button Button(string label, Action click, Brush? background = null, Brush? foreground = null)
    {
        var button = new Button
        {
            Content = label, Padding = new Thickness(11, 5, 11, 5), Margin = new Thickness(0, 0, 6, 6),
            Background = background ?? Grey, Foreground = foreground ?? Brushes.Black, BorderThickness = new Thickness(0)
        };
        button.Click += (_, _) => click();
        return button;
    }

    public static StackPanel Column(params UIElement[] children) => Stack(Orientation.Vertical, children);
    public static StackPanel Row(params UIElement[] children) => Stack(Orientation.Horizontal, children);

    private static StackPanel Stack(Orientation orientation, UIElement[] children)
    {
        var panel = new StackPanel { Orientation = orientation };
        foreach (var child in children) panel.Children.Add(child);
        return panel;
    }

    /// <summary>The largest size in the icon, for showing the logo at full quality.</summary>
    public static System.Windows.Media.Imaging.BitmapFrame Logo() => Icon().Decoder.Frames.OrderByDescending(frame => frame.PixelWidth).First();

    public static System.Windows.Media.Imaging.BitmapFrame Icon() => System.Windows.Media.Imaging.BitmapFrame.Create(
        typeof(Ui).Assembly.GetManifestResourceStream("app.ico")!,
        System.Windows.Media.Imaging.BitmapCreateOptions.None, System.Windows.Media.Imaging.BitmapCacheOption.OnLoad);
}
