#Requires -Version 7.4
<#
.SYNOPSIS
    Test, build, push and publish a Tern release from this PC.
.EXAMPLE
    .\release.ps1 0.2.0
    .\release.ps1 0.2.0 -Notes "What changed"
#>
param(
    [Parameter(Mandatory)] [ValidatePattern('^\d+\.\d+\.\d+$')] [string]$Version,
    [string]$Notes
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true  # a failing cargo, git or gh stops the script
Set-Location $PSScriptRoot
$tag = "v$Version"
$exe = 'target\release\tern.exe'
$setup = 'target\release\Tern-Setup.exe'

# Check everything that could go wrong before changing anything.
if (git status --porcelain) { throw 'Commit or stash your changes first, so the release matches the source.' }
if ((git branch --show-current) -ne 'main') { throw 'Switch to main first.' }
gh auth status | Out-Null
git fetch --quiet --tags origin
if ([int](git rev-list --count 'HEAD..origin/main')) { throw 'origin/main has newer commits. Pull first.' }
if (git tag --list $tag) { throw "$tag already exists." }

try {
    $toml = Get-Content Cargo.toml -Raw
    [IO.File]::WriteAllText("$PSScriptRoot\Cargo.toml", ([regex]'(?m)^version = "[^"]+"').Replace($toml, "version = `"$Version`"", 1))
    cargo test --quiet
    cargo build --release --quiet
    Copy-Item $exe $setup -Force  # the same program: under this name, it installs itself
}
catch {
    git checkout --quiet -- Cargo.toml Cargo.lock
    throw
}

if (git status --porcelain) {
    git add Cargo.toml Cargo.lock
    git commit --quiet -m "Release $tag"
}
git push origin main
$notesArgs = if ($Notes) { @('--notes', $Notes) } else { @('--generate-notes') }
gh release create $tag $setup $exe --target (git rev-parse HEAD) --title "Tern $Version" @notesArgs

# Update the copy at the repo root, which shortcuts may point to. It's locked while Tern is running.
try { Copy-Item $exe tern.exe -Force }
catch { Write-Host 'Tern is open, so .\tern.exe was not updated. Close it and copy target\release\tern.exe over it.' -ForegroundColor Yellow }
Write-Host "Published $tag." -ForegroundColor Green
