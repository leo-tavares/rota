param(
    [string]$Repository = (Join-Path $PSScriptRoot '../../../..')
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $Repository).Path
Get-Command cargo,ffmpeg -CommandType Application | Out-Null
$recording = Join-Path ([IO.Path]::GetTempPath()) ('rota-demo-' + [guid]::NewGuid())
New-Item -ItemType Directory -Path $recording | Out-Null

$examples = Join-Path $root 'examples'
$createdExamples = !(Test-Path -LiteralPath $examples)
$exampleName = 'rota_demo_capture'
$example = Join-Path $examples "$exampleName.rs"
$dialogCopy = Join-Path $examples "_$exampleName.rs"
if ((Test-Path -LiteralPath $example) -or (Test-Path -LiteralPath $dialogCopy)) { throw 'A Rota capture example already exists.' }
Push-Location -LiteralPath $root
try {
    if ($createdExamples) { New-Item -ItemType Directory -Path $examples | Out-Null }
    $source = (Get-Content -Raw -Encoding utf8 (Join-Path $PSScriptRoot 'capture.rs')).Replace('CAPTURE_DIALOG_MODULE', "_$exampleName.rs")
    $dialogs = (Get-Content -Raw -Encoding utf8 'src/dialogs.rs').Replace('mod environments;', '#[path = "../src/dialogs/environments.rs"] mod environments;')
    [IO.File]::WriteAllText($example, $source)
    [IO.File]::WriteAllText($dialogCopy, $dialogs)

    cargo run --quiet --locked --example $exampleName -- $recording
    if ($LASTEXITCODE -ne 0) { throw "Rota capture failed ($LASTEXITCODE)." }
} finally {
    foreach ($file in $example, $dialogCopy) {
        if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file }
    }
    if ($createdExamples -and (Test-Path -LiteralPath $examples) -and !(Get-ChildItem -LiteralPath $examples -Force)) {
        Remove-Item -LiteralPath $examples
    }
    Pop-Location
}

$inputFrames = Join-Path $recording '%04d.png'
$gif = Join-Path $recording 'rota-classic-demo.gif'
$sheet = Join-Path $recording 'contact-sheet.png'
ffmpeg -v error -framerate 10 -i $inputFrames -filter_complex 'split[a][b];[a]palettegen=max_colors=160:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle' -loop 0 $gif
if ($LASTEXITCODE -ne 0) { throw "GIF encoding failed ($LASTEXITCODE)." }
ffmpeg -v error -i $gif -vf "select='eq(n,3)+eq(n,15)+eq(n,31)+eq(n,49)',scale=550:-1,tile=2x2" -frames:v 1 $sheet
if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $sheet)) { throw 'Could not read the GIF keyframes.' }
Write-Output "Contact sheet: $sheet"
Write-Output "GIF: $gif"
