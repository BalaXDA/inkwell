using System.Net;
using System.Text;
using Inkwell.Core;
using Xunit;

public class CoreTests
{
    private class Stub(string body, HttpStatusCode status = HttpStatusCode.OK) : HttpMessageHandler
    {
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancel) =>
            Task.FromResult(new HttpResponseMessage(status) { Content = new StringContent(body, Encoding.UTF8) });
    }

    private static GeminiProvider Gemini(string body, HttpStatusCode status = HttpStatusCode.OK) =>
        new("k", "m", new HttpClient(new Stub(body, status)));

    private static async Task<List<LlmEvent>> Collect(ILlmProvider provider)
    {
        var events = new List<LlmEvent>();
        await foreach (var item in provider.Stream(new LlmRequest("Hi"))) events.Add(item);
        return events;
    }

    private const string Delta = "data: {\"event_type\":\"step.delta\",\"delta\":{\"type\":\"text\",\"text\":\"Héllo\"}}\r\n\r\n";
    private const string Done = "data: {\"event_type\":\"interaction.completed\",\"interaction\":{\"id\":\"v1\",\"status\":\"completed\"}}\n\n";

    [Fact]
    public async Task StreamsText() =>
        Assert.Equal([new LlmEvent("Héllo"), new LlmEvent("", true, "v1")], await Collect(Gemini(Delta + Done)));

    [Fact]
    public async Task CutOffReplyIsAnError() =>
        await Assert.ThrowsAsync<ProviderException>(() => Collect(Gemini(Delta)));

    [Fact]
    public async Task RetriesWhenModelIsMissing()
    {
        var provider = new FallbackProvider(Gemini("{}", HttpStatusCode.NotFound),
            () => Task.FromResult<ILlmProvider>(Gemini(Delta + Done)));
        Assert.Equal("Héllo", (await Collect(provider))[0].Text);
    }

    [Fact]
    public void PicksNewestStableLite() => Assert.Equal("gemini-3.5-flash-lite", GeminiProvider.PickLite(
        ["gemini-3.1-flash-lite", "gemini-3.5-flash-lite", "gemini-3.9-flash-lite-preview", "gemini-3.8-flash"]));

    [Fact]
    public void FindsChangedWords() => Assert.Equal(
        [new(DiffKind.Same, "I "), new(DiffKind.Removed, "has"), new(DiffKind.Added, "have"), new Segment(DiffKind.Same, " a cat.")],
        TextDiff.Segments("I has a cat.", "I have a cat."));

    [Fact]
    public void SplitsOptions() =>
        Assert.Equal(["One", "Two\nlines"], Prompts.ParseOptions("One\n---\nTwo\nlines\n --- \n"));

    [Fact]
    public void ToneSkipsProofread()
    {
        var actions = Actions.All("English", []);
        Assert.DoesNotContain("casual", Prompts.System([], "casual", actions[0]));
        Assert.Contains("casual", Prompts.System(["Santosh"], "casual", actions[1]));
    }

    [Fact]
    public void SettingsRoundTrip()
    {
        var path = Path.Combine(Path.GetTempPath(), $"inkwell-{Guid.NewGuid()}.json");
        var settings = new Settings { Language = "Hindi", Commands = [new("c", "Short", "Shorter", ActionKind.Inline)] };
        JsonFile.Save(path, settings);
        var loaded = JsonFile.Load<Settings>(path);
        File.Delete(path);
        Assert.Equal("Hindi", loaded.Language);
        Assert.Equal("Short", loaded.Commands[0].Name);
        Assert.Equal(0x20u, loaded.Hotkeys["main"].Key);
    }

    [Fact]
    public void ComparesVersions()
    {
        Assert.True(Versions.IsNewer("v1.10.0", "1.9.3"));
        Assert.False(Versions.IsNewer("1.2.0", "1.2.0.0"));
    }
}
