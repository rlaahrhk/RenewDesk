# 앱 화면(ui/)이나 docs의 js·css가 바뀌면 다시 실행해 데모를 새로 묶는다: docs\demo\build.ps1 -Esbuild <esbuild.exe 경로>
param([Parameter(Mandatory)][string]$Esbuild)
$ErrorActionPreference = 'Stop'
$ui = Resolve-Path "$PSScriptRoot\..\..\ui"
$utf8 = New-Object Text.UTF8Encoding $false
# 최상위 await가 있어 async 함수로 감싼다. 모듈이 아니어서 파일을 바로 열어도 돌아간다.
& $Esbuild "$ui\main.js" --bundle --minify --format=esm --charset=utf8 --define:fetch=demoFetch --external:./dong.js '--banner:js=(async()=>{' '--footer:js=})()' "--outfile=$PSScriptRoot\app.js"
if ($LASTEXITCODE) { throw 'esbuild 실패' }
# 글꼴은 홈페이지와 같은 웹 글꼴을 쓴다.
$css = [IO.File]::ReadAllText("$ui\style.css", $utf8) -replace '(?m)^@font-face.*\r?\n', '' -replace '\bPretendard\b', '"Pretendard Variable"'
[IO.File]::WriteAllText("$PSScriptRoot\style.css", $css, $utf8)
$html = [IO.File]::ReadAllText("$ui\index.html", $utf8)
$head = '<link rel="stylesheet" href="https://cdn.jsdelivr.net/gh/orioncactus/pretendard@v1.3.9/dist/web/variable/pretendardvariable-dynamic-subset.min.css"><link rel="stylesheet" href="style.css"><link rel="stylesheet" href="demo.css">'
$caps = '<body><div class="caps" aria-hidden="true"><i class="coral"></i><i class="cobalt"></i><i class="lemon"></i></div>'
$tail = '<div id="cursor"><svg viewBox="0 0 26 26"><path d="M4 3v18l5-4.600 3.200 7 3.400-1.500-3.200-6.900H19z" fill="#fff" stroke="#111" stroke-width="1.400" stroke-linejoin="round"/></svg></div><script src="data.js"></script><script src="demo.js"></script><script src="app.js"></script>'
$html = $html.Replace('<link rel="stylesheet" href="style.css">', $head).Replace('<body>', $caps).Replace('<script type="module" src="main.js"></script>', $tail)
# 새 파일과 브라우저에 남은 예전 파일이 섞이지 않게, 내용으로 만든 버전을 주소에 붙인다.
$docs = Resolve-Path "$PSScriptRoot\.."
$all = ("$docs\site.js", "$docs\style.css", "$PSScriptRoot\app.js", "$PSScriptRoot\style.css", "$PSScriptRoot\data.js", "$PSScriptRoot\demo.js", "$PSScriptRoot\demo.css" | ForEach-Object { [IO.File]::ReadAllText($_, $utf8) -replace '\r', '' }) -join ''
$v = [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash($utf8.GetBytes($all))).Replace('-', '').Substring(0, 8).ToLower()
$html = $html -replace '"((?:style|demo)\.css|(?:data|demo|app)\.js)"', "`"`$1?v=$v`""
$page = [IO.File]::ReadAllText("$docs\index.html", $utf8) -replace '"(demo/index\.html|style\.css|site\.js)(\?v=\w+)?"', "`"`$1?v=$v`""
[IO.File]::WriteAllText("$docs\index.html", $page, $utf8)

[IO.File]::WriteAllText("$PSScriptRoot\index.html", $html, $utf8)
