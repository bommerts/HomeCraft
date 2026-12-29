#Requires -Version 7.0
# Package the built HomeCraft.exe: installer, portable app, ZIP and the copy
# with the older download name. With -Publish, also create the GitHub release.
[CmdletBinding()]
param([switch]$Publish)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
Push-Location $PSScriptRoot
try {
    $version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value
    $built = (Get-Item HomeCraft.exe).VersionInfo.ProductVersion
    if ($built -ne $version) { throw "HomeCraft.exe is $built but Cargo.toml says $version. Run build.ps1 first." }
    $name = "HomeCraft-$version-win-x64"
    New-Item -ItemType Directory -Force release | Out-Null
    & "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" /Qp HomeCraft.iss
    if ($LASTEXITCODE) { throw 'Installer build failed.' }
    Copy-Item HomeCraft.exe "release\$name-Portable.exe" -Force
    Copy-Item HomeCraft.exe "release\$name.exe" -Force
    Compress-Archive -Path HomeCraft.exe, LICENSE -DestinationPath "release\$name.zip" -Force
    $files = "$name-Setup.exe", "$name-Portable.exe", "$name.exe", "$name.zip" | ForEach-Object { Get-Item "release\$_" }
    $hashes = @{}
    foreach ($file in $files) { $hashes[$file.Name] = (Get-FileHash $file).Hash.ToLowerInvariant() }
    $hashes.GetEnumerator() | Sort-Object Name | ForEach-Object { "$($_.Value)  $($_.Name)" }
    if (!$Publish) { return }

    $tag = "v$version"
    $repo = 'bommerts/HomeCraft'
    if ((Get-Content .github/release-notes.md -TotalCount 1) -notlike "HomeCraft $version *") { throw "Update .github/release-notes.md for $version." }
    git fetch origin
    $commit = git rev-parse HEAD
    if ($commit -ne (git rev-parse origin/main)) { throw 'Push the release commit to main first.' }
    if (git status --porcelain --untracked-files=no) { throw 'Commit or set aside the changed files first.' }
    if (git ls-remote --tags origin "refs/tags/$tag") { throw "$tag already exists." }
    gh release create $tag @($files.FullName) --repo $repo --target $commit --draft --title "HomeCraft $version" --notes-file .github/release-notes.md
    if ($LASTEXITCODE) { throw 'Release creation failed.' }
    # Publish only after GitHub reports the same bytes.
    $assets = gh release view $tag --repo $repo --json assets --jq .assets | ConvertFrom-Json
    foreach ($file in $files) {
        $asset = $assets | Where-Object name -eq $file.Name
        if (!$asset -or $asset.digest -ne "sha256:$($hashes[$file.Name])") { throw "$($file.Name) did not upload correctly. The draft was kept." }
    }
    gh release edit $tag --repo $repo --draft=false --latest
    if ($LASTEXITCODE) { throw 'The draft could not be published.' }
} finally {
    Pop-Location
}
