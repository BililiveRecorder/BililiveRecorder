using System;
using System.Net;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Text;
using Jint;
using Jint.Native;
using Jint.Native.Object;
using Jint.Runtime;
using Jint.Runtime.Interop;

namespace BililiveRecorder.Core.Scripting.Runtime
{
    internal static class JintFetchSync
    {
        public static ClrFunction Create(Engine engine)
        {
            return new ClrFunction(engine, "fetchSync", (thisObj, args) => CallImpl(engine, args));
        }

        private static JsValue CallImpl(Engine engine, JsValue[] arguments)
        {
            if (arguments.Length == 0)
                throw new JavaScriptException(engine.Intrinsics.Error, "1 argument required, but only 0 present.");

            if (arguments[0] is not JsString urlString)
                throw new JavaScriptException(engine.Intrinsics.Error, "Only url string is supported as the 1st argument.");

            ObjectInstance? initObject = null;
            if (arguments.Length > 1)
                initObject = arguments[1] is not ObjectInstance arg1
                    ? throw new JavaScriptException(engine.Intrinsics.Error, "The provided value is not of type 'RequestInit'.")
                    : arg1;
            try
            {
                return Run(engine, urlString, initObject);
            }
            catch (Exception ex)
            {
                var b = new StringBuilder("Request failed: ");
                FormatClrException(b, ex);

                throw new JavaScriptException(engine.Intrinsics.Error, b.ToString());
            }
        }

        private static void FormatClrException(StringBuilder b, Exception ex)
        {
start:
            if (ex is AggregateException ae)
            {
                if (ae.InnerExceptions.Count == 0)
                {
                    goto treatAsNormalException;
                }

                if (ae.InnerExceptions.Count == 1)
                {
                    // the following is equivalent of calling
                    // FormatClrException(b, ae.InnerExceptions[0]); return;
                    ex = ae.InnerExceptions[0];
                    goto start;
                }

                // there are at least 2 exceptions
                b.Append(ae.Message);
                b.Append(": [");
                FormatClrException(b, ae.InnerExceptions[0]);
                for (var i = 1; i < ae.InnerExceptions.Count; i++)
                {
                    b.Append(',');
                    FormatClrException(b, ae.InnerExceptions[i]);
                }
                b.Append(']');
                return;
            }

treatAsNormalException:

            b.Append(ex.Message);

            if (ex.InnerException != null)
            {
                b.Append(" (");
                FormatClrException(b, ex.InnerException);
                b.Append(')');
            }
        }

        internal static (HttpRequestMessage Request, bool ThrowOnRedirect) CreateRequest(
            Engine engine, string url, ObjectInstance? initObject, HttpClientHandler handler)
        {
            var requestMessage = new HttpRequestMessage(HttpMethod.Get, url);
            var throwOnRedirect = false;
            MediaTypeHeaderValue? contentType = null;

            if (initObject is not null)
            {
                foreach (var kv in initObject.GetOwnProperties())
                {
                    var key = kv.Key;
                    var value = kv.Value;

                    if (!key.IsString())
                        continue;

                    switch (key.AsString())
                    {
                        case "body":
                            SetRequestBody(engine, requestMessage, value.Value);
                            break;
                        case "headers":
                            contentType = SetRequestHeaders(engine, requestMessage, value.Value);
                            break;
                        case "method":
                            SetRequestMethod(requestMessage, value.Value);
                            break;
                        case "redirect":
                            {
                                var redirect = value.Value;
                                if (redirect is JsNull or JsUndefined)
                                    break;
                                switch (redirect.ToString())
                                {
                                    case "follow":
                                        handler.AllowAutoRedirect = true;
                                        break;
                                    case "manual":
                                        handler.AllowAutoRedirect = false;
                                        break;
                                    case "error":
                                        handler.AllowAutoRedirect = false;
                                        throwOnRedirect = true;
                                        break;
                                    default:
                                        throw new JavaScriptException(engine.Intrinsics.Error, $"'{redirect}' is not a valid value for 'redirect'.");
                                }
                                break;
                            }
                        case "referrer":
                            {
                                var referrer = value.Value;
                                if (referrer is JsNull or JsUndefined)
                                    break;
                                requestMessage.Headers.Referrer = new System.Uri(referrer.ToString());
                                break;
                            }
                        case "cache":
                        case "credentials":
                        case "integrity":
                        case "keepalive":
                        case "mode":
                        case "referrerPolicy":
                        case "signal":
                        default:
                            break;
                    }
                }
            }

            // The script can specify headers before the body creates the content.
            if (contentType is not null)
            {
                if (requestMessage.Content is null)
                    throw new JavaScriptException(engine.Intrinsics.Error, "Content-Type requires a string body.");

                requestMessage.Content.Headers.ContentType = contentType;
            }

            return (requestMessage, throwOnRedirect);
        }

        private static JsObject Run(Engine engine, JsString urlString, ObjectInstance? initObject)
        {
            var handler = new HttpClientHandler
            {
                UseCookies = false,
                UseDefaultCredentials = false,
                UseProxy = false,
            };

            var httpClient = new HttpClient(handler);
            var (requestMessage, throwOnRedirect) = CreateRequest(engine, urlString.ToString(), initObject, handler);

#pragma warning disable VSTHRD002 // Avoid problematic synchronous waits
            var resp = httpClient.SendAsync(requestMessage).Result;

            if (throwOnRedirect && (resp.StatusCode is (HttpStatusCode)301 or (HttpStatusCode)302 or (HttpStatusCode)303 or (HttpStatusCode)307 or (HttpStatusCode)308))
            {
                throw new JavaScriptException(engine.Intrinsics.Error, $"'Failed to fetch, Status code: {(int)resp.StatusCode}.");
            }

            var respString = resp.Content.ReadAsStringAsync().Result;
#pragma warning restore VSTHRD002 // Avoid problematic synchronous waits

            var respHeaders = new JsObject(engine);
            foreach (var respHeader in resp.Headers)
                respHeaders.Set(respHeader.Key, string.Join(", ", respHeader.Value));

            var result = new JsObject(engine);
            result.Set("body", respString);
            result.Set("headers", respHeaders);
            result.Set("ok", resp.IsSuccessStatusCode);
            result.Set("status", (int)resp.StatusCode);
            result.Set("statusText", resp.ReasonPhrase);
            return result;
        }

        private static void SetRequestMethod(HttpRequestMessage requestMessage, JsValue value)
        {
            if (value is JsNull or JsUndefined)
                return;

            var method = value.ToString();
            requestMessage.Method = method.ToUpperInvariant() switch
            {
                "HEAD" => HttpMethod.Head,
                "GET" => HttpMethod.Get,
                "POST" => HttpMethod.Post,
                "PUT" => HttpMethod.Put,
                "DELETE" => HttpMethod.Delete,
                "OPTIONS" => HttpMethod.Options,
                "TRACE" => HttpMethod.Trace,
                _ => new HttpMethod(method),
            };
        }

        private static MediaTypeHeaderValue? SetRequestHeaders(Engine engine, HttpRequestMessage requestMessage, JsValue value)
        {
            if (value is JsNull or JsUndefined)
                return null;

            MediaTypeHeaderValue? contentType = null;

            void SetHeader(string name, string headerValue)
            {
                if (headerValue.Contains("\r") || headerValue.Contains("\n"))
                    throw new JavaScriptException(engine.Intrinsics.Error, "Invalid newline in header value.");

                if (name.Equals("Content-Type", StringComparison.OrdinalIgnoreCase))
                {
                    contentType = MediaTypeHeaderValue.Parse(headerValue);
                    return;
                }

                requestMessage.Headers.Remove(name);
                requestMessage.Headers.TryAddWithoutValidation(name, headerValue);
            }

            if (value is JsArray arrayInstance)
            {
                foreach (var item in arrayInstance)
                {
                    if (item is not JsArray header || header.Length != 2)
                        throw new JavaScriptException(engine.Intrinsics.Error, "The header object must contain exactly two elements.");

                    SetHeader(header[0].ToString(), header[1].ToString());
                }
            }
            else if (value is ObjectInstance objectInstance)
            {
                foreach (var header in objectInstance.GetOwnProperties())
                    SetHeader(header.Key.ToString(), header.Value.Value.ToString());
            }
            else
            {
                throw new JavaScriptException(engine.Intrinsics.Error, "Only object or array is supported for 'header'.");
            }

            return contentType;
        }

        private static void SetRequestBody(Engine engine, HttpRequestMessage requestMessage, JsValue value)
        {
            if (value is JsNull or JsUndefined)
                return;

            if (value is not JsString jsString)
                throw new JavaScriptException(engine.Intrinsics.Error, "Only string is supported for 'body'.");

            requestMessage.Content = new StringContent(jsString.ToString());
        }
    }
}
