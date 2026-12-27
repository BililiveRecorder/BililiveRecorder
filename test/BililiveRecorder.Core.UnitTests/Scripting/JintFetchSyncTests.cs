using System;
using System.Net.Http;
using System.Text;
using System.Threading.Tasks;
using BililiveRecorder.Core.Scripting.Runtime;
using Jint;
using Jint.Runtime;
using Xunit;

namespace BililiveRecorder.Core.UnitTests.Scripting
{
    public class JintFetchSyncTests
    {
        private static HttpRequestMessage CreateRequest(string options)
        {
            var engine = new Engine();
            var init = engine.Evaluate($"({{ method: 'POST', {options} }})").AsObject();
            using var handler = new HttpClientHandler();
            return JintFetchSync.CreateRequest(engine, "http://localhost/", init, handler).Request;
        }

        [Theory]
        [InlineData("headers: { 'Content-Type': 'application/json', 'X-Test': 'ok' }, body: '{}'")]
        [InlineData("body: '{}', headers: { 'content-type': 'application/json', 'X-Test': 'ok' }")]
        [InlineData("headers: [['X-Test', 'ok'], ['CoNtEnT-TyPe', 'application/json']], body: '{}'")]
        [InlineData("body: '{}', headers: [['Content-Type', 'application/json'], ['X-Test', 'ok']]")]
        public void AppliesContentTypeRegardlessOfPropertyOrder(string options)
        {
            using var request = CreateRequest(options);

            Assert.Equal("application/json", Assert.Single(request.Content!.Headers.GetValues("Content-Type")));
            Assert.Equal("ok", Assert.Single(request.Headers.GetValues("X-Test")));
            Assert.Single(request.Headers);
        }

        [Fact]
        public void ReplacesContentTypeOnEmptyStringBody()
        {
            using var request = CreateRequest("body: '', headers: [['Content-Type', 'text/plain'], ['content-type', 'application/json']]");

            Assert.Equal("application/json", Assert.Single(request.Content!.Headers.GetValues("Content-Type")));
        }

        [Theory]
        [InlineData("headers: { 'Content-Type': 'application/json' }")]
        [InlineData("body: null, headers: [['Content-Type', 'application/json']]")]
        [InlineData("body: '{}', headers: [['Content-Type']]")]
        [InlineData("body: '{}', headers: [['X-Test', 'bad\\r\\nvalue']]")]
        public void RejectsInvalidHeaderOptions(string options)
        {
            Assert.Throws<JavaScriptException>(() => CreateRequest(options));
        }

        [Fact]
        public void RejectsInvalidMediaType()
        {
            Assert.Throws<FormatException>(() => CreateRequest("body: '{}', headers: { 'Content-Type': 'invalid' }"));
        }

        [Fact]
        public async Task PreservesContentTypeParametersAndUtf8BodyAsync()
        {
            using var request = CreateRequest("body: '\"开播\"', headers: { 'Content-Type': 'application/json; charset=utf-8' }");

            Assert.Equal("application/json; charset=utf-8", request.Content!.Headers.ContentType!.ToString());
            Assert.Equal(Encoding.UTF8.GetBytes("\"开播\""), await request.Content.ReadAsByteArrayAsync());
        }

        [Theory]
        [InlineData("{ 'X-Test': 'ok' }")]
        [InlineData("[['X-Test', 'ok']]")]
        public void PreservesDefaultContentType(string headers)
        {
            using var request = CreateRequest($"headers: {headers}, body: ''");

            Assert.Equal("text/plain; charset=utf-8", request.Content!.Headers.ContentType!.ToString());
            Assert.Equal("ok", Assert.Single(request.Headers.GetValues("X-Test")));
            Assert.Single(request.Headers);
        }
    }
}
