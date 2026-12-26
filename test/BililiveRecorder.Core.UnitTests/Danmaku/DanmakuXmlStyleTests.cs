using System.Linq;
using System.Xml.Linq;
using Jint;
using Xunit;

namespace BililiveRecorder.Core.UnitTests.Danmaku
{
    public class DanmakuXmlStyleTests
    {
        [Theory]
        [InlineData("2023-06-27T21:08:42.3139221+08:00", "3.970", "2023-06-27T21:08:46.2839221+08:00")]
        [InlineData("2023-06-27T08:08:42.3139221-05:00", "0.000", "2023-06-27T21:08:42.3139221+08:00")]
        [InlineData("2024-02-29T15:59:59.9999999Z", "86400.001", "2024-03-02T00:00:00.0009999+08:00")]
        [InlineData("2024-12-31T21:44:59.999+05:45", "0.001", "2025-01-01T00:00:00.0000000+08:00")]
        [InlineData("", "3.970", "—")]
        [InlineData("2023-02-29T00:00:00Z", "3.970", "—")]
        [InlineData("2023-06-27T21:08:42", "3.970", "—")]
        [InlineData("2023-06-27T21:08:42+08:00", "", "—")]
        [InlineData("2023-06-27T21:08:42+08:00", "3.970s", "—")]
        [InlineData("2023-06-27T21:08:42.3139221+08:00", "3970", "2023-06-27T22:14:52.3139221+08:00")]
        // 小数逗号会让录制、跨区域合并和再次合并的参数多出一到两段。
        [InlineData("2023-06-27T21:08:42.3139221+08:00", "0,375", "—")]
        [InlineData("2023-06-27T21:08:42.3139221+08:00", "3970,000", "—")]
        [InlineData("2023-06-27T21:08:42.3139221+08:00", "25,000,375", "—")]
        public void ShowsBeijingTimeFromRecordingTimeline(string start, string seconds, string expected)
        {
            // 用生成文件内的脚本计算，参数第五项固定，只有录制起点和相对时间参与推算。
            var script = XElement.Parse(DanmakuXmlStyle.Content).Descendants("script").Single().Value;
            using var engine = new Engine();
            engine.SetValue("startTime", start);
            engine.SetValue("parameters", $"{seconds},1,25,16777215,1687871325100,0,12345678,0");
            engine.Execute("""
                const cells = [{}, {}, {}, { appendChild() {} }, {}, { textContent: parameters }];
                const document = {
                    getElementById() { return { textContent: startTime }; },
                    querySelectorAll() { return [{ cells }]; },
                    createElement() { return {}; }
                };
                """);
            engine.Execute(script);
            Assert.Equal(expected, engine.Evaluate("cells[2].textContent").AsString());
            if (seconds == "3.970")
                Assert.Equal("00:00:03.970", engine.Evaluate("cells[1].textContent").AsString());
        }
    }
}
