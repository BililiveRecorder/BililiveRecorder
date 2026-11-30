# 组装 RS 录播姬的 Windows 发布包：GUI + 录制核心 CLI
# 用法：pwsh tools\package.ps1 [-OutDir <目录>] [-SkipCli]
param(
    [string]$OutDir = "E:\AI-models\RS录播姬",
    [switch]$SkipCli
)

$ErrorActionPreference = 'Stop'

$guiRoot  = Split-Path -Parent $PSScriptRoot          # ...\BililiveRecorder_RustGui
$repoRoot = Split-Path -Parent $guiRoot               # ...\BililiveRecorder
$dist     = Join-Path $guiRoot 'dist\RS录播姬'
$version  = (Select-String -Path (Join-Path $guiRoot 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value

if ($SkipCli) {
    # 跳过 CLI 发布时不能清空 dist，否则会把已经发布好的 cli\ 一起删掉
    if (-not (Test-Path (Join-Path $dist 'cli\BililiveRecorder.Cli.exe'))) {
        throw "指定了 -SkipCli，但 $dist\cli 里没有录制核心，请先完整跑一次打包"
    }
}
elseif (Test-Path $dist) {
    Remove-Item -LiteralPath $dist -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $dist | Out-Null

if (-not $SkipCli) {
    Write-Host '== 发布录制核心 CLI（win-x64 自包含，不需要用户装 .NET）=='
    $cliProj = Join-Path $repoRoot 'BililiveRecorder.Cli\BililiveRecorder.Cli.csproj'
    & dotnet publish $cliProj -c Release -r win-x64 --self-contained true `
        -p:PublishSingleFile=false -p:DebugType=None -p:DebugSymbols=false `
        -o (Join-Path $dist 'cli') --nologo
    if ($LASTEXITCODE -ne 0) { throw 'CLI 发布失败' }
}

Write-Host '== 编译 GUI =='
& cargo build --release --manifest-path (Join-Path $guiRoot 'Cargo.toml')
if ($LASTEXITCODE -ne 0) { throw 'GUI 编译失败' }

Copy-Item (Join-Path $guiRoot 'target\release\bililiverecorder-rustgui.exe') (Join-Path $dist 'RS录播姬.exe') -Force

# 清掉试跑留下的运行时文件，发布包里不要带日志和个人设置
foreach ($junk in @('cli\logs', 'data', '录播文件')) {
    $p = Join-Path $dist $junk
    if (Test-Path $p) { Remove-Item -LiteralPath $p -Recurse -Force }
}

$readme = @'
RS 录播姬
=========

直接双击 RS录播姬.exe 即可：首次启动会自动拉起同目录 cli\ 里的录制核心，
并在本目录生成 data\（设置、日志、config.json）和 录播文件\（录像）。

目录说明
  RS录播姬.exe        界面
  cli\                录制核心（BililiveRecorder.Cli），由界面自动管理
  data\config.json    录制设置（全局 + 每个房间），核心读写
  data\gui-settings.json  界面自己的设置
  data\cli.log        录制核心日志
  录播文件\           默认录像保存目录（可在「设置」里改）

常用操作
  添加房间：输入房间号、直播间链接（live.bilibili.com/12345 等）或短号后回车/点「添加」；
      主播主页链接 space.bilibili.com/xxx 不支持
  管理房间：卡片右上「…」里可打开直播间、复制房间号/标题、单独设置房间，
      房间设置里每个选项可「跟随全局」或单独覆盖（注意：文件名模板只能是全局的）
  批量操作：工具栏「刷新全部 / 全部开始 / 全部停止 / 自动录制全开 / 自动录制全关」
  查找房间：工具栏搜索框支持标题、主播名、房间号；右侧可切排序与状态筛选
  日志：底部表格按级别着色，可只看某个级别，点「复制」把当前列表复制到剪贴板
  播放正在录的文件：房间卡片右侧「⏵ 播放」，默认用系统关联程序；
      想要边录边看，把设置里的播放器指向 ffplay.exe 即可追到直播最新画面
  修改保存目录：设置 → 连接与界面 → 录制文件保存目录（保存后核心会自动重启）
  修改录制行为：设置 → 常用录制（录制模式、分段、弹幕、文件名模板、Webhook），
      设置 → 高级录制（网络、时序、用户脚本）。每个选项勾上才覆盖默认值。
  房间目录名与文件名：由「文件名模板」决定，默认是
      房间号-主播名/录制-房间号-时间-标题.flv；改完可点「用示例数据测试」预览结果
  排查设置问题：命令行运行 RS录播姬.exe --dump-settings（会打印读到/回写的全部设置）
  后台录制：设置 → 连接与界面 → 勾选「点关闭按钮时最小化，录制继续」，
      之后关窗口只是收进任务栏，录制不停；要真正退出请点工具栏右上角「退出」

更多：https://rec.danmuji.org/
'@
Set-Content -Path (Join-Path $dist '使用说明.txt') -Value $readme -Encoding utf8

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$zip = Join-Path $OutDir "RS录播姬-$version-win64.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path (Join-Path $dist '*') -DestinationPath $zip -CompressionLevel Optimal

$cliExe = Join-Path $dist 'cli\BililiveRecorder.Cli.exe'
Write-Host ''
Write-Host ('GUI  ：' + (Join-Path $dist 'RS录播姬.exe'))
Write-Host ('CLI  ：' + $cliExe + '  （存在：' + (Test-Path $cliExe) + '）')
Write-Host ('压缩包：' + $zip)
