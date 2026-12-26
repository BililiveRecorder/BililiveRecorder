namespace BililiveRecorder
{
    // 录制和工具箱合并共用此样式，两个项目分别编译。
    internal static class DanmakuXmlStyle
    {
        public const string Content = """
            <z:stylesheet version="1.0" id="s" xml:id="s" xmlns:z="http://www.w3.org/1999/XSL/Transform">
                <z:output method="html"/>
                <z:template match="/">
                    <html>
                        <meta name="viewport" content="width=device-width"/>
                        <title>mikufans录播姬弹幕文件 - <z:value-of select="/i/BililiveRecorderRecordInfo/@name"/></title>
                        <style>
                            body{margin:0}h1,h2,p,table{margin-left:5px}table{border-spacing:0}
                            td,th{border:1px solid grey;padding:1px}th{position:sticky;top:0;background:#4098de}
                            tr:hover{background:#d9f4ff}div{overflow:auto;max-height:80vh;max-width:100vw;width:fit-content}
                            #dm td:nth-child(3){white-space:nowrap}
                        </style>
                        <h1><a href="https://rec.danmuji.org">mikufans录播姬</a>弹幕XML文件</h1>
                        <p>预览需要浏览器支持内嵌 XSLT 和 JavaScript。</p>
                        <p>文件用法参考文档 <a href="https://rec.danmuji.org/user/danmaku/">https://rec.danmuji.org/user/danmaku/</a></p>
                        <table>
                            <tr><td>录播姬版本</td><td><z:value-of select="/i/BililiveRecorder/@version"/></td></tr>
                            <tr><td>房间号</td><td><z:value-of select="/i/BililiveRecorderRecordInfo/@roomid"/></td></tr>
                            <tr><td>主播名</td><td><z:value-of select="/i/BililiveRecorderRecordInfo/@name"/></td></tr>
                            <tr><td>录制开始时间</td><td id="record-start"><z:value-of select="/i/BililiveRecorderRecordInfo/@start_time"/></td></tr>
                            <tr><td><a href="#d">弹幕</a></td><td>共<z:value-of select="count(/i/d)"/>条记录</td></tr>
                            <tr><td><a href="#guard">上船</a></td><td>共<z:value-of select="count(/i/guard)"/>条记录</td></tr>
                            <tr><td><a href="#sc">SC</a></td><td>共<z:value-of select="count(/i/sc)"/>条记录</td></tr>
                            <tr><td><a href="#gift">礼物</a></td><td>共<z:value-of select="count(/i/gift)"/>条记录</td></tr>
                        </table>
                        <h2 id="d">弹幕</h2>
                        <p>出现时刻按录制时间轴推算，包含合并时设置的偏移量，可能与实际发送时刻有差异。无法推算时显示“—”。</p>
                        <div id="dm"><table>
                            <tr><th>用户名</th><th>出现时间</th><th>出现时刻（北京时间）</th><th>用户ID</th><th>弹幕</th><th>参数</th></tr>
                            <z:for-each select="/i/d">
                                <tr>
                                    <td><z:value-of select="@user"/></td>
                                    <td></td><td></td><td></td>
                                    <td><z:value-of select="."/></td>
                                    <td><z:value-of select="@p"/></td>
                                </tr>
                            </z:for-each>
                        </table></div>
                        <script><![CDATA[
                            function parseStart(text) {
                                const match = /^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)(?:\.(\d{1,7}))?(Z|[+-](?:(?:0\d|1[0-3]):[0-5]\d|14:00))$/.exec(text);
                                if (!match) return null;
                                const [, local, fraction = '', zone] = match;
                                // 排除 Date 自动进位的非法日期。没有明确时区时不使用浏览器本地时间。
                                const date = new Date(local + 'Z');
                                if (!(date.getUTCFullYear() > 0) || date.toISOString().slice(0, 19) !== local) return null;
                                return { beijing: Date.parse(local + zone) + 8 * 3600000, ticks: Number(fraction.padEnd(7, '0')) };
                            }

                            function appearanceTime(start, seconds) {
                                if (!start) return '—';
                                // Date 只处理整秒。单独累加秒内的 100 ns 刻度，保留录制起点的七位小数。
                                const [whole, fraction = ''] = seconds.split('.');
                                const ticks = start.ticks + Number(fraction.padEnd(7, '0'));
                                const date = new Date(start.beijing + (Number(whole) + Math.floor(ticks / 10000000)) * 1000);
                                const year = date.getUTCFullYear();
                                if (!(year >= 1 && year <= 9999)) return '—';
                                return date.toISOString().slice(0, 19) + '.' + String(ticks % 10000000).padStart(7, '0') + '+08:00';
                            }

                            const start = parseStart(document.getElementById('record-start').textContent);
                            for (const { cells } of document.querySelectorAll('#dm tr + tr')) {
                                const p = cells[5].textContent.split(',');
                                const seconds = Number(p[0]);
                                if (/^\d+(?:\.\d{1,7})?$/.test(p[0]) && Number.isSafeInteger(Math.floor(seconds) * 1000)) {
                                    const hours = String(Math.floor(seconds / 3600)).padStart(2, '0');
                                    const minutes = String(Math.floor(seconds / 60) % 60).padStart(2, '0');
                                    cells[1].textContent = `${hours}:${minutes}:${(seconds % 60).toFixed(3).padStart(6, '0')}`;
                                    // 小数逗号会拆开秒数，参数不是八段时不能只凭首段推算时刻。
                                    cells[2].textContent = p.length === 8 ? appearanceTime(start, p[0]) : '—';
                                } else {
                                    cells[1].textContent = cells[2].textContent = '—';
                                }
                                if (p[6]) {
                                    const link = document.createElement('a');
                                    link.target = '_blank';
                                    link.rel = 'nofollow noreferrer';
                                    link.href = 'https://space.bilibili.com/' + p[6];
                                    link.textContent = p[6];
                                    cells[3].appendChild(link);
                                }
                            }
                        ]]></script>
                        <h2 id="guard">舰长购买</h2>
                        <div><table>
                            <tr><th>用户名</th><th>用户ID</th><th>舰长等级</th><th>购买数量</th><th>出现时间</th></tr>
                            <z:for-each select="/i/guard">
                                <tr><td><z:value-of select="@user"/></td><td><a rel="nofollow noreferrer"><z:attribute name="href"><z:text>https://space.bilibili.com/</z:text><z:value-of select="@uid" /></z:attribute><z:value-of select="@uid"/></a></td><td><z:value-of select="@level"/></td><td><z:value-of select="@count"/></td><td><z:value-of select="@ts"/></td></tr>
                            </z:for-each>
                        </table></div>
                        <h2 id="sc">SuperChat 醒目留言</h2>
                        <div><table>
                            <tr><th>用户名</th><th>用户ID</th><th>内容</th><th>显示时长</th><th>价格</th><th>出现时间</th></tr>
                            <z:for-each select="/i/sc">
                                <tr><td><z:value-of select="@user"/></td><td><a rel="nofollow noreferrer"><z:attribute name="href"><z:text>https://space.bilibili.com/</z:text><z:value-of select="@uid" /></z:attribute><z:value-of select="@uid"/></a></td><td><z:value-of select="."/></td><td><z:value-of select="@time"/></td><td><z:value-of select="@price"/></td><td><z:value-of select="@ts"/></td></tr>
                            </z:for-each>
                        </table></div>
                        <h2 id="gift">礼物</h2>
                        <div><table>
                            <tr><th>用户名</th><th>用户ID</th><th>礼物名</th><th>礼物数量</th><th>出现时间</th></tr>
                            <z:for-each select="/i/gift">
                                <tr><td><z:value-of select="@user"/></td><td><a rel="nofollow noreferrer"><z:attribute name="href"><z:text>https://space.bilibili.com/</z:text><z:value-of select="@uid" /></z:attribute><z:value-of select="@uid"/></a></td><td><z:value-of select="@giftname"/></td><td><z:value-of select="@giftcount"/></td><td><z:value-of select="@ts"/></td></tr>
                            </z:for-each>
                        </table></div>
                    </html>
                </z:template>
            </z:stylesheet>
            """;
    }
}
