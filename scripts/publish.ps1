#!/usr/bin/env pwsh
<#
.SYNOPSIS
    Build, sign and publish New UI Buddy to the OpenIDEA community marketplace.

.DESCRIPTION
    One release, in one command:
      tests -> wasm build -> signed package -> GitHub release
      -> pull request that lists the package in l0ng-ai/openidea-plugins.

    The version comes from plugin.toml and must already be committed and pushed
    (HEAD = origin/main); the script refuses to publish uncommitted code. It
    keeps earlier versions in the registry entry and never rewrites a tag or a
    release that already exists.

    Requires cargo (the -Toolchain version), openidea-plugin, git and an
    authenticated gh. The publisher key is never read from the repository.

.PARAMETER Version
    Expected release version. Defaults to plugin.toml and must match it,
    Cargo.toml and Cargo.lock.

.PARAMETER Key
    Path to the Ed25519 publisher key. Defaults to $env:OPENIDEA_PUBLISHER_KEY.

.PARAMETER Publisher
    Publisher id in the manifest. Defaults to thridhero.

.PARAMETER Toolchain
    Rust toolchain for tests and the wasm build. Defaults to 1.96.0.

.PARAMETER OpenideaPlugin
    The openidea-plugin CLI: a path or a command name. Defaults to
    openidea-plugin from PATH.

.PARAMETER RegistryFork
    Your fork of the registry, owner/name. Defaults to
    thridhero/openidea-plugins.

.PARAMETER RegistryUpstream
    The registry that receives the pull request. Defaults to
    l0ng-ai/openidea-plugins.

.PARAMETER NotesFile
    Markdown release notes. Defaults to plugin.toml's change-notes.

.PARAMETER RegistryBranch
    Branch of your registry fork for this update. Defaults to plugin-<version>;
    pass another name when reusing a version after a failed attempt.

.PARAMETER SkipRelease
    Reuse the existing v<version> release instead of creating it: verify the
    package asset against the one just built, then only submit the registry pull
    request. For recovering a publish whose registry step failed.

.PARAMETER SkipPublish
    Stop after the tested, signed package and its SHA-256. Nothing is pushed
    and no release or pull request is created.

.PARAMETER DryRun
    Validate the repository, version, tools and Git state, print what would
    happen, and stop before building or publishing.

.EXAMPLE
    pwsh scripts/publish.ps1 -Key ..\.new-ui-buddy-publisher\thridhero.key

.EXAMPLE
    pwsh scripts/publish.ps1 -DryRun -Key ..\.new-ui-buddy-publisher\thridhero.key
#>
[CmdletBinding()]
param(
    [string]$Version,
    [string]$Key = $env:OPENIDEA_PUBLISHER_KEY,
    [string]$Publisher = 'thridhero',
    [string]$Toolchain = '1.96.0',
    [string]$OpenideaPlugin = 'openidea-plugin',
    [string]$RegistryFork = 'thridhero/openidea-plugins',
    [string]$RegistryUpstream = 'l0ng-ai/openidea-plugins',
    [string]$RegistryBranch,
    [string]$NotesFile,
    [switch]$SkipRelease,
    [switch]$SkipPublish,
    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

function Write-Step([string]$Message) { Write-Host "==> $Message" -ForegroundColor Cyan }
function Write-Info([string]$Message) { Write-Host "    $Message" }
function Fail([string]$Message) { throw $Message }

function Assert-ExitCode([string]$What) {
    if ($LASTEXITCODE -ne 0) { Fail "$What failed (exit $LASTEXITCODE)" }
}

function Resolve-CommandPath([string]$Name) {
    $command = Get-Command $Name -ErrorAction SilentlyContinue
    if (-not $command) { Fail "找不到命令 $Name；请先安装并加入 PATH。" }
    return $command.Source
}

# rustup/cargo and the plugin CLI usually live in ~/.cargo/bin; non-login shells may miss it.
$cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
if ((Test-Path -LiteralPath $cargoBin) -and (($env:PATH -split [IO.Path]::PathSeparator) -notcontains $cargoBin)) {
    $env:PATH = $cargoBin + [IO.Path]::PathSeparator + $env:PATH
}

$manifestPath = Join-Path $root 'plugin.toml'
if (-not (Test-Path -LiteralPath $manifestPath)) { Fail "找不到 $manifestPath" }
$manifest = Get-Content -LiteralPath $manifestPath -Raw

$id = [regex]::Match($manifest, '(?m)^id\s*=\s*"([^"]+)"').Groups[1].Value
$name = [regex]::Match($manifest, '(?m)^name\s*=\s*"([^"]+)"').Groups[1].Value
$manifestVersion = [regex]::Match($manifest, '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
if (-not $id -or -not $name -or -not $manifestVersion) { Fail 'plugin.toml 缺少 id、name 或 version。' }

if (-not $Version) { $Version = $manifestVersion }
if ($Version -ne $manifestVersion) {
    Fail "plugin.toml 的版本是 $manifestVersion，但 -Version 是 $Version；先修改 plugin.toml。"
}

$cargoToml = Get-Content -LiteralPath (Join-Path $root 'Cargo.toml') -Raw
$crateName = [regex]::Match($cargoToml, '(?m)^name\s*=\s*"([^"]+)"').Groups[1].Value
$cargoVersion = [regex]::Match($cargoToml, '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
if ($cargoVersion -ne $Version) { Fail "Cargo.toml 的版本是 $cargoVersion，与 plugin.toml 的 $Version 不一致。" }

$lock = Get-Content -LiteralPath (Join-Path $root 'Cargo.lock') -Raw
$lockVersion = [regex]::Match($lock, '(?ms)^name = "' + [regex]::Escape($crateName) + '"\r?\nversion = "([^"]+)"').Groups[1].Value
if ($lockVersion -ne $Version) { Fail "Cargo.lock 中 $crateName 的版本是 $lockVersion，与 $Version 不一致（运行一次 cargo 以更新锁文件）。" }

$git = Resolve-CommandPath 'git'
$cargo = Resolve-CommandPath 'cargo'
$gh = if ($SkipPublish) { $null } else { Resolve-CommandPath 'gh' }
$cli = if ($OpenideaPlugin -match '[\\/]' -or (Test-Path -LiteralPath $OpenideaPlugin)) {
    (Resolve-Path -LiteralPath $OpenideaPlugin).Path
} else {
    Resolve-CommandPath $OpenideaPlugin
}
$tag = "v$Version"

if (-not $DryRun) {
    if (-not $Key) { Fail '缺少发布者密钥：设置 OPENIDEA_PUBLISHER_KEY 或传 -Key <path>。' }
    if (-not (Test-Path -LiteralPath $Key)) { Fail "找不到密钥文件 $Key" }
    $keyPath = (Resolve-Path -LiteralPath $Key).Path
} elseif ($Key -and (Test-Path -LiteralPath $Key)) {
    $keyPath = (Resolve-Path -LiteralPath $Key).Path
}

$origin = ((& $git -C $root remote get-url origin | Out-String).Trim())
Assert-ExitCode 'git remote get-url'
$origin = $origin -replace '\.git$', ''
if ($origin -notmatch 'github\.com[:/]([^/]+/[^/]+)$') { Fail "无法从 origin 解析 GitHub 仓库：$origin" }
$repoSlug = $Matches[1]

Write-Info "插件：$id $Version（$name）"
Write-Info "仓库：$repoSlug"
Write-Info "仓库根目录：$root"

if (-not $SkipPublish) {
    Write-Step '检查 Git 状态'
    & $git -C $root fetch origin --quiet
    Assert-ExitCode 'git fetch'
    $dirty = (& $git -C $root status --porcelain --untracked-files=no)
    if ($dirty) { Fail ("工作区有未提交的跟踪文件改动：`n" + ($dirty -join "`n")) }
    $head = ((& $git -C $root rev-parse HEAD | Out-String).Trim())
    $remoteHead = ((& $git -C $root rev-parse origin/main | Out-String).Trim())
    if ($head -ne $remoteHead) {
        Fail "HEAD $head 与 origin/main $remoteHead 不一致；先 commit 并 push 要发布的版本。"
    }
    $email = ((& $git -C $root config user.email | Out-String).Trim())
    if (-not $email) { Fail 'Git 未配置 user.email；登记仓库的提交需要它。' }

    $remoteTag = ((& $git -C $root ls-remote --tags origin "refs/tags/$tag" | Out-String).Trim())
    Assert-ExitCode 'git ls-remote'
    & $gh release view $tag --repo $repoSlug --json tagName 2>$null | Out-Null
    $releaseExists = ($LASTEXITCODE -eq 0)
    if ($SkipRelease) {
        if (-not $releaseExists) { Fail "-SkipRelease 需要 Release $tag 已存在。" }
        Write-Info "复用现有 Release $tag（校验资产后只提交登记 PR）。"
    } elseif (-not $DryRun) {
        if ($remoteTag) { Fail "标签 $tag 已存在；不能重复发布同一版本。" }
        if ($releaseExists) { Fail "Release $tag 已存在；不能重复发布同一版本。" }
    } elseif ($remoteTag -or $releaseExists) {
        Write-Info "注意：$tag 已存在，真正发布会在这里停止。"
    }
}

if ($DryRun) {
    Write-Step 'Dry run'
    Write-Info "测试：$cargo +$Toolchain test"
    Write-Info "构建：$cli build"
    Write-Info "签名：$cli pack . --key <publisher key> --publisher $Publisher"
    $target = if ($head) { "（目标 $head）" } else { '' }
    if ($SkipRelease) {
        Write-Info "发布：复用现有 Release $tag（不新建）"
    } else {
        Write-Info "发布：Release $tag$target"
    }
    Write-Info "登记：PR 到 $RegistryUpstream（$id $Version）"
    Write-Info '未执行任何构建、推送或发布。'
    exit 0
}

Write-Step "测试（Rust $Toolchain）"
Push-Location $root
try {
    & $cargo "+$Toolchain" test --target-dir (Join-Path $root 'target')
    Assert-ExitCode 'cargo test'
} finally {
    Pop-Location
}

Write-Step '构建 wasm 并签名'
$env:RUSTUP_TOOLCHAIN = $Toolchain
Push-Location $root
try {
    & $cli build
    Assert-ExitCode 'openidea-plugin build'
    & $cli pack . --key $keyPath --publisher $Publisher
    Assert-ExitCode 'openidea-plugin pack'
} finally {
    Pop-Location
}

$packageFile = "$id-$Version.oiplugin"
$built = Join-Path $root $packageFile
if (-not (Test-Path -LiteralPath $built)) { Fail "pack 没有生成 $packageFile" }
$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force -Path $dist | Out-Null
$packagePath = Join-Path $dist $packageFile
Move-Item -Force -LiteralPath $built -Destination $packagePath

Write-Step '校验签名包'
& $cli check $packagePath
Assert-ExitCode 'openidea-plugin check'
$sha = (Get-FileHash -Algorithm SHA256 -LiteralPath $packagePath).Hash.ToLowerInvariant()
$size = (Get-Item -LiteralPath $packagePath).Length
Write-Info "$packagePath ($size bytes)"
Write-Info "SHA-256 $sha"

if ($SkipPublish) {
    Write-Step '已停止在签名包（-SkipPublish）'
    Write-Info "SHA-256 $sha"
    exit 0
}

if ($SkipRelease) {
    Write-Step "复用 GitHub Release $tag"
    $assetDigest = ((& $gh release view $tag --repo $repoSlug --json assets --jq ('.assets[] | select(.name == "' + $packageFile + '") | .digest') | Out-String).Trim())
    Assert-ExitCode 'gh release view'
    if (-not $assetDigest) { Fail "Release $tag 没有 $packageFile" }
    if ($assetDigest -ne "sha256:$sha") {
        Fail "Release 资产的哈希是 $assetDigest，本地包是 sha256:$sha；不能复用。"
    }
} else {
    Write-Step "创建 GitHub Release $tag"
    if ($NotesFile) {
        if (-not (Test-Path -LiteralPath $NotesFile)) { Fail "找不到发布说明 $NotesFile" }
        $notes = Get-Content -LiteralPath $NotesFile -Raw
    } else {
        $match = [regex]::Match($manifest, "(?ms)^change-notes\s*=\s*'''(.+?)'''")
        if (-not $match.Success) { Fail 'plugin.toml 没有 change-notes；传 -NotesFile 提供发布说明。' }
        $body = $match.Groups[1].Value.Trim() -replace '(?m)^• ', '- '
        $notes = "New in {0}`n`n{1}`n`nInstall: Settings › Plugins › Install Plugin from Disk…, or get it from the OpenIDEA marketplace." -f $Version, $body
    }

    $notesPath = Join-Path ([IO.Path]::GetTempPath()) "new-ui-buddy-$Version-release-notes.md"
    [IO.File]::WriteAllText($notesPath, $notes, [Text.UTF8Encoding]::new($false))
    try {
        & $gh release create $tag $packagePath --repo $repoSlug --target $head --title "$name $Version" --notes-file $notesPath
        Assert-ExitCode 'gh release create'
    } finally {
        Remove-Item -Force -LiteralPath $notesPath -ErrorAction SilentlyContinue
    }
}
$releaseUrl = ((& $gh release view $tag --repo $repoSlug --json url --jq '.url' | Out-String).Trim())
Assert-ExitCode 'gh release view'
Write-Info "Release: $releaseUrl"

Write-Step '更新社区登记仓库并开 PR'
$forkOwner = ($RegistryFork -split '/')[0]
$branch = if ($RegistryBranch) { $RegistryBranch } else { "plugin-$Version" }
$temp = Join-Path ([IO.Path]::GetTempPath()) ("openidea-registry-{0}-{1}" -f $Version, [guid]::NewGuid().ToString('N').Substring(0, 8))
$packageUrl = "https://github.com/$repoSlug/releases/download/$tag/$packageFile"
$prUrl = $null
try {
    & $gh repo clone $RegistryFork $temp
    Assert-ExitCode 'gh repo clone'
    & $git -C $temp remote add upstream "https://github.com/$RegistryUpstream.git"
    Assert-ExitCode 'git remote add upstream'
    & $git -C $temp fetch --quiet upstream main
    Assert-ExitCode 'git fetch upstream'
    & $git -C $temp checkout --quiet -b $branch upstream/main
    Assert-ExitCode 'git checkout'

    $entry = Join-Path $temp "plugins/$id.toml"
    if (-not (Test-Path -LiteralPath $entry)) { Fail "登记仓库没有 plugins/$id.toml" }
    $entryText = Get-Content -LiteralPath $entry -Raw
    if ($entryText -match ('(?m)^version = "' + [regex]::Escape($Version) + '"')) {
        Fail "登记仓库里已经有 $id $Version，不需要再次提交。"
    }
    $existingBranch = ((& $git -C $temp ls-remote --heads origin $branch | Out-String).Trim())
    Assert-ExitCode 'git ls-remote registry'
    if ($existingBranch) { Fail "分支 $branch 已存在于 $RegistryFork；请先删除它或换一个版本。" }

    $block = "`n`n[[versions]]`nversion = `"$Version`"`npackage = `"$packageUrl`"`nsha256 = `"$sha`""
    $updated = $entryText.TrimEnd() + $block + "`n"
    [IO.File]::WriteAllText($entry, $updated, [Text.UTF8Encoding]::new($false))

    & $git -C $temp add "plugins/$id.toml"
    Assert-ExitCode 'git add'
    & $git -C $temp commit -m "Update $id to $Version"
    Assert-ExitCode 'git commit'
    & $git -C $temp push -u origin $branch
    Assert-ExitCode 'git push registry'

    $prBodyPath = Join-Path ([IO.Path]::GetTempPath()) "new-ui-buddy-$Version-pr.md"
    $prBody = @'
**Plugin:** `{0}` — https://github.com/{1}

**What changed:** {2} — [release notes]({3}).

- [x] The package is built from the listed repository and signed with my publisher key.
- [x] `openidea-plugin check <package>` passes.
'@ -f $id, $repoSlug, $Version, $releaseUrl
    [IO.File]::WriteAllText($prBodyPath, $prBody, [Text.UTF8Encoding]::new($false))
    try {
        $existing = ((& $gh pr list --repo $RegistryUpstream --head "${forkOwner}:${branch}" --state open --json url --jq '.[0].url' 2>$null | Out-String).Trim())
        if ($LASTEXITCODE -eq 0 -and $existing) {
            $prUrl = $existing
            Write-Info "已有 PR：$prUrl"
        } else {
            $prUrl = ((& $gh pr create --repo $RegistryUpstream --base main --head "${forkOwner}:${branch}" --title "Update $id to $Version" --body-file $prBodyPath | Out-String).Trim())
            Assert-ExitCode 'gh pr create'
        }
    } finally {
        Remove-Item -Force -LiteralPath $prBodyPath -ErrorAction SilentlyContinue
    }
} finally {
    if (Test-Path -LiteralPath $temp) { Remove-Item -Recurse -Force -LiteralPath $temp -ErrorAction SilentlyContinue }
}

Write-Step '完成'
Write-Info "Release: $releaseUrl"
Write-Info "Registry PR: $prUrl"
Write-Info "SHA-256: $sha"
