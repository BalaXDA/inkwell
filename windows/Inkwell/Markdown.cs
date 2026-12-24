using System.Text.RegularExpressions;
using System.Windows.Documents;

namespace Inkwell;

/// <summary>Shows the Markdown that models typically reply with.</summary>
internal static class Markdown
{
    public static FlowDocument Render(string text)
    {
        var document = new FlowDocument { PagePadding = new Thickness(0), FontFamily = new FontFamily("Segoe UI"), FontSize = 13.5 };
        var lines = text.Replace("\r\n", "\n").Split('\n');
        List? list = null;
        for (var i = 0; i < lines.Length; i++)
        {
            var line = lines[i].Trim();
            var bullet = Regex.Match(line, @"^([-*+•]|\d+[.)])\s+(.*)$");
            if (bullet.Success)
            {
                var marker = char.IsDigit(bullet.Groups[1].Value[0]) ? TextMarkerStyle.Decimal : TextMarkerStyle.Disc;
                if (list is null || list.MarkerStyle != marker)
                    document.Blocks.Add(list = new List { MarkerStyle = marker, Margin = new Thickness(0, 0, 0, 8), Padding = new Thickness(22, 0, 0, 0) });
                list.ListItems.Add(new ListItem(Paragraph(bullet.Groups[2].Value, 0)));
                continue;
            }
            if (line.Length == 0) continue;
            list = null;
            if (line.StartsWith("```"))
            {
                var code = new List<string>();
                while (++i < lines.Length && !lines[i].Trim().StartsWith("```")) code.Add(lines[i]);
                document.Blocks.Add(new Paragraph(new Run(string.Join("\n", code))) { FontFamily = new FontFamily("Consolas"), Background = Ui.Grey, Padding = new Thickness(8) });
            }
            else if (line.StartsWith('|') && i + 1 < lines.Length && Regex.IsMatch(lines[i + 1], @"^\s*\|[\s:|-]+$"))
            {
                var table = new Table { CellSpacing = 0 };
                var rows = new TableRowGroup();
                table.RowGroups.Add(rows);
                for (var row = i; row < lines.Length && lines[row].Trim().StartsWith('|'); row++, i = row - 1)
                {
                    if (row == i + 1 && rows.Rows.Count == 1) continue;
                    var cells = new TableRow { FontWeight = rows.Rows.Count == 0 ? FontWeights.SemiBold : FontWeights.Normal };
                    foreach (var cell in lines[row].Trim().Trim('|').Split('|'))
                        cells.Cells.Add(new TableCell(Paragraph(cell.Trim(), 0)) { BorderBrush = Ui.Grey, BorderThickness = new Thickness(0, 0, 0, 1), Padding = new Thickness(4) });
                    rows.Rows.Add(cells);
                }
                document.Blocks.Add(table);
            }
            else if (Regex.Match(line, @"^#{1,6}\s+(.*)$") is { Success: true } heading)
            {
                var block = Paragraph(heading.Groups[1].Value, 6);
                block.FontSize = 15.5;
                block.FontWeight = FontWeights.SemiBold;
                document.Blocks.Add(block);
            }
            else document.Blocks.Add(Paragraph(line, 8));
        }
        return document;
    }

    private static Paragraph Paragraph(string text, double bottom)
    {
        var paragraph = new Paragraph { Margin = new Thickness(0, 0, 0, bottom) };
        foreach (var part in Regex.Split(text, @"(\*\*[^*]+\*\*|\*[^*\s][^*]*\*|`[^`]+`)"))
        {
            if (part.Length > 4 && part.StartsWith("**") && part.EndsWith("**")) paragraph.Inlines.Add(new Bold(new Run(part[2..^2])));
            else if (part.Length > 2 && part.StartsWith('*') && part.EndsWith('*')) paragraph.Inlines.Add(new Italic(new Run(part[1..^1])));
            else if (part.Length > 2 && part.StartsWith('`') && part.EndsWith('`'))
                paragraph.Inlines.Add(new Run(part[1..^1]) { FontFamily = new FontFamily("Consolas"), Background = Ui.Grey });
            else paragraph.Inlines.Add(new Run(part));
        }
        return paragraph;
    }
}
