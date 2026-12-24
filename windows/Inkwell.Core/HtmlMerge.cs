using System.Net;
using System.Text;
using System.Text.RegularExpressions;

namespace Inkwell.Core;

/// <summary>Carries the formatting of copied HTML over to edited text.</summary>
public static partial class HtmlMerge
{
    [GeneratedRegex(@"<!--[\s\S]*?-->|<[^>]*>|[^<]+")]
    private static partial Regex Parts();

    [GeneratedRegex(@"<(b|strong|i|em|u|s|a|code|mark|sub|sup|h[1-6]|ul|ol)[\s>]|font-weight:\s*(bold|[6-9]00)|font-style:\s*italic", RegexOptions.IgnoreCase)]
    private static partial Regex Formatting();

    [GeneratedRegex(@"^</?(p|div|li|ul|ol|br|h[1-6]|tr|table|blockquote)[\s/>]", RegexOptions.IgnoreCase)]
    private static partial Regex Block();

    /// <summary>
    /// Returns the fragment with <paramref name="edited"/> as its text, or null when there is
    /// no formatting to keep or the HTML doesn't match the selected text.
    /// </summary>
    public static string? Apply(string fragment, string selected, string edited)
    {
        if (!Formatting().IsMatch(fragment)) return null;

        var parts = Parts().Matches(fragment).Select(match => match.Value).ToList();
        var text = new StringBuilder();   // Visible text.
        var owner = new List<int>();      // Which part each character came from; -1 for a line break.
        void Break()
        {
            while (text.Length > 0 && text[^1] == ' ') { text.Length--; owner.RemoveAt(owner.Count - 1); }
            if (text.Length > 0 && text[^1] != '\n') { text.Append('\n'); owner.Add(-1); }
        }
        var hidden = false;
        for (var i = 0; i < parts.Count; i++)
        {
            var part = parts[i];
            if (part.StartsWith('<'))
            {
                if (Regex.IsMatch(part, @"^<(style|script)\b", RegexOptions.IgnoreCase)) hidden = true;
                if (Regex.IsMatch(part, @"^</(style|script)\b", RegexOptions.IgnoreCase)) hidden = false;
                if (Block().IsMatch(part)) Break();
                continue;
            }
            if (hidden) continue;
            foreach (var raw in WebUtility.HtmlDecode(part))
            {
                var c = raw is ' ' or '\t' or '\r' or '\n' ? ' ' : raw;
                if (c == ' ' && (text.Length == 0 || text[^1] is ' ' or '\n')) continue;
                text.Append(c);
                owner.Add(i);
            }
        }
        while (text.Length > 0 && text[^1] is ' ' or '\n') { text.Length--; owner.RemoveAt(owner.Count - 1); }

        var visible = text.ToString().Replace('\u00a0', ' ');
        if (Words(visible) != Words(selected)) return null;

        var target = Regex.Replace(edited.Replace("\r\n", "\n").Trim(), @"\s*\n\s*", "\n");
        var output = parts.Select(part => part.StartsWith('<') ? null : new StringBuilder()).ToList();
        var position = 0;
        var replacing = -1;
        var droppedBreak = false;
        int Nearest() => position > 0 ? owner.Take(position).LastOrDefault(o => o >= 0, -1) : owner.FirstOrDefault(o => o >= 0, -1);

        foreach (var segment in TextDiff.Segments(visible, target))
        {
            if (segment.Kind == DiffKind.Added)
            {
                var added = segment.Text;
                if (droppedBreak && added.Contains('\n')) added = added.Remove(added.IndexOf('\n'), 1);
                var into = replacing >= 0 ? replacing : Nearest();
                if (into < 0) return null;
                output[into]!.Append(WebUtility.HtmlEncode(added).Replace("\n", "<br>"));
                continue;
            }
            replacing = -1;
            droppedBreak = false;
            foreach (var _ in segment.Text)
            {
                var from = owner[position];
                if (segment.Kind == DiffKind.Same && from >= 0)
                    output[from]!.Append(WebUtility.HtmlEncode(text[position].ToString()));
                else if (segment.Kind == DiffKind.Removed)
                {
                    if (from < 0) droppedBreak = true;
                    else if (replacing < 0) replacing = from;
                }
                position++;
            }
        }
        return string.Concat(parts.Select((part, i) => output[i]?.ToString() ?? part));
    }

    private static string Words(string text) =>
        string.Join(' ', text.Replace('\u00a0', ' ').Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries));

    private const string Start = "<!--StartFragment-->", End = "<!--EndFragment-->";

    /// <summary>The copied part of a Windows "HTML Format" clipboard value.</summary>
    public static string? Fragment(string clipboard)
    {
        var from = clipboard.IndexOf(Start, StringComparison.Ordinal);
        var to = clipboard.IndexOf(End, StringComparison.Ordinal);
        return from >= 0 && to > from ? clipboard[(from + Start.Length)..to] : null;
    }

    /// <summary>Wraps a fragment in the Windows "HTML Format" header, whose offsets are in UTF-8 bytes.</summary>
    public static string ClipboardValue(string fragment)
    {
        const string header = "Version:0.9\r\nStartHTML:{0:D10}\r\nEndHTML:{1:D10}\r\nStartFragment:{2:D10}\r\nEndFragment:{3:D10}\r\n";
        const string prefix = "<html><body>" + Start, suffix = End + "</body></html>";
        var startHtml = string.Format(header, 0, 0, 0, 0).Length;
        var startFragment = startHtml + prefix.Length;
        var endFragment = startFragment + Encoding.UTF8.GetByteCount(fragment);
        return string.Format(header, startHtml, endFragment + suffix.Length, startFragment, endFragment) + prefix + fragment + suffix;
    }
}
