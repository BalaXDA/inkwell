using System.Text;
using Inkwell.Core;
using Xunit;

public class HtmlMergeTests
{
    [Fact]
    public void KeepsBoldAndLinks() => Assert.Equal(
        "<p>See <b>the</b> <a href=\"https://x.y\">docs</a> now</p>",
        HtmlMerge.Apply("<p>See <b>teh</b> <a href=\"https://x.y\">docs</a> now</p>", "See teh docs now", "See the docs now"));

    [Fact]
    public void KeepsParagraphs() => Assert.Equal(
        "<p><i>I have</i> a cat.</p><p>It is &lt;big&gt;.</p>",
        HtmlMerge.Apply("<p><i>I has</i> a cat.</p><p>It is &lt;big&gt;.</p>", "I has a cat.\r\n\r\nIt is <big>.", "I have a cat.\n\nIt is <big>."));

    [Fact]
    public void GivesUpWhenPlainOrDifferent()
    {
        Assert.Null(HtmlMerge.Apply("<p>plain</p>", "plain", "Plain"));
        Assert.Null(HtmlMerge.Apply("<b>other</b>", "plain", "Plain"));
    }

    [Fact]
    public void ClipboardOffsetsPointAtTheFragment()
    {
        var value = HtmlMerge.ClipboardValue("<b>Héllo</b>");
        var bytes = Encoding.UTF8.GetBytes(value);
        int Offset(string name) => int.Parse(value.Split(name + ":")[1][..10]);
        Assert.Equal("<b>Héllo</b>", Encoding.UTF8.GetString(bytes[Offset("StartFragment")..Offset("EndFragment")]));
        Assert.Equal(bytes.Length, Offset("EndHTML"));
        Assert.Equal("<b>Héllo</b>", HtmlMerge.Fragment(value));
    }
}
