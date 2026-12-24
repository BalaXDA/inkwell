namespace Inkwell.Core;

public enum DiffKind { Same, Removed, Added }
public record Segment(DiffKind Kind, string Text);

/// <summary>Word-level differences between two texts.</summary>
public static class TextDiff
{
    // Words, whitespace runs, or single punctuation marks.
    private static List<string> Tokens(string text) =>
        System.Text.RegularExpressions.Regex.Matches(text, @"[\p{L}\p{M}\p{N}'’]+|\s+|.")
            .Select(match => match.Value).ToList();

    public static List<Segment> Segments(string original, string edited)
    {
        var a = Tokens(original);
        var b = Tokens(edited);
        var result = new List<Segment>();
        void Add(DiffKind kind, string text)
        {
            if (result.Count > 0 && result[^1].Kind == kind)
                result[^1] = new Segment(kind, result[^1].Text + text);
            else result.Add(new Segment(kind, text));
        }
        // Too large to compare word by word: show it as one replacement.
        if ((long)a.Count * b.Count > 4_000_000)
        {
            Add(DiffKind.Removed, original);
            Add(DiffKind.Added, edited);
            return result;
        }
        var length = new int[a.Count + 1, b.Count + 1];
        for (var i = a.Count - 1; i >= 0; i--)
            for (var j = b.Count - 1; j >= 0; j--)
                length[i, j] = a[i] == b[j] ? length[i + 1, j + 1] + 1 : Math.Max(length[i + 1, j], length[i, j + 1]);
        int x = 0, y = 0;
        while (x < a.Count || y < b.Count)
        {
            if (x < a.Count && y < b.Count && a[x] == b[y]) { Add(DiffKind.Same, a[x]); x++; y++; }
            else if (x < a.Count && (y == b.Count || length[x + 1, y] >= length[x, y + 1])) Add(DiffKind.Removed, a[x++]);
            else Add(DiffKind.Added, b[y++]);
        }
        return result;
    }
}
