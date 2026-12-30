# Updates Stremio Zen from this checkout: fetches main, and when it has
# commits the running copy wasn't built from, fast-forwards to them, builds with the `update`
# profile and puts the new exe in the old one's place. Since 0.16.2 the app does the same by
# itself (crates/app/src/update); this is for doing it by hand, and for the versions before that,
# which start it. From anywhere:
#
#   powershell -ExecutionPolicy Bypass -File tools\update-from-source.ps1 -Exe target\release\stremio-zen.exe
#
# -Exe    the copy to update. It can be running: Windows lets a running exe be renamed, so the old
#         one becomes stremio-zen.exe.old, and the app deletes that once the new one has had its
#         window for a minute, or goes back to it if the new one won't open.
# -Built  the commit that copy was built from. The app passes its own; without it, this checkout's.
# -Check  only looks: exit 0 when there's nothing new, 10 when there is, 1 with the reason on the
#         last line when it can't update.
#
# Main holds finished versions only. A checkout on the branch from before there was a main goes
# over to it with the first update; that branch stays in it, unchanged.
#
# It never touches uncommitted work: a checkout with changes to tracked files, on another branch,
# or with commits GitHub doesn't have is left as it is. Nothing is replaced until the build has
# finished, so a failed one leaves the copy you have. Where the app keeps its data isn't touched.
param(
    [Parameter(Mandatory)] [string] $Exe,
    [string] $Built = '',
    [switch] $Check
)
$ErrorActionPreference = 'Stop'
$branch = 'main'
$former = 'claude/project-thread-i0iqq9'
$repo = Split-Path $PSScriptRoot -Parent
$log = Join-Path $repo 'target/update-from-source.log'
$suffix = [System.IO.Path]::GetExtension($Exe)
$made = Join-Path $repo "target/update/stremio-zen$suffix"

if (-not (Get-Command git -ErrorAction SilentlyContinue)) {
    Write-Output 'Git is not installed or not on PATH. It comes from https://git-scm.com.'
    exit 1
}
# Rust's own installer puts cargo there. An app that was open meanwhile has the PATH from before.
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $env:PATH += [System.IO.Path]::PathSeparator + (Join-Path $HOME '.cargo/bin')
}
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Output 'Rust is not installed or not on PATH. It comes from https://rustup.rs, with the C++ build tools it asks for.'
    exit 1
}

# Git's answer, or an error in git's words. Its progress goes to stderr, which Windows PowerShell
# would take for a failure, so that is let through here.
function Git-Says {
    $ErrorActionPreference = 'Continue'
    $said = & git -C $repo @args 2>&1
    if ($LASTEXITCODE) { throw "git $($args[0]) failed: $(($said | Out-String).Trim())" }
    ($said | Out-String).Trim()
}

function Git-Agrees {
    $ErrorActionPreference = 'Continue'
    & git -C $repo @args 2>&1 | Out-Null
    -not $LASTEXITCODE
}

# Held open while an update runs, so a second one is told. It goes with this process, however
# that ends.
function Take-Lock {
    $path = Join-Path (Git-Says rev-parse --absolute-git-dir) 'stremio-zen-update.lock'
    try {
        [System.IO.File]::Open($path, 'OpenOrCreate', 'ReadWrite', 'None')
    } catch {
        throw 'Stremio Zen is already updating. Its build window shows how far it has got.'
    }
}

# What main has on top of the copy, or an error when this checkout can't move there.
function Find-News {
    $on = if (Git-Agrees symbolic-ref -q HEAD) { Git-Says symbolic-ref --short HEAD } else { 'no branch' }
    if ($on -notin $branch, $former) {
        throw "$repo is on $on, not $branch. Run `"git switch $branch`" in it, then update again."
    }
    if (Git-Says status --porcelain --untracked-files=no) {
        throw "$repo has uncommitted changes. Commit or stash them, then update again."
    }
    try { Git-Says fetch --quiet origin $branch | Out-Null } catch { throw "Couldn't fetch $branch from GitHub. $($_.Exception.Message)" }
    $target = Git-Says rev-parse FETCH_HEAD
    $head = Git-Says rev-parse HEAD
    # All of it has to be on GitHub: in main, or for the branch from before main, in that one.
    $safe = Git-Agrees merge-base --is-ancestor $head $target
    if (-not $safe -and $on -eq $former -and (Git-Agrees fetch --quiet origin $former)) {
        $safe = Git-Agrees merge-base --is-ancestor $head FETCH_HEAD
    }
    if (-not $safe) {
        throw "$on in $repo has commits that GitHub doesn't. Push them, then update again."
    }
    # Going over from the old branch, the main that's here may have commits of its own too.
    if ($on -ne $branch -and (Git-Agrees rev-parse --verify --quiet "refs/heads/$branch") -and
        -not (Git-Agrees merge-base --is-ancestor "refs/heads/$branch" $target)) {
        throw "$branch in $repo has commits that GitHub's doesn't. Push them, then update again."
    }
    $from = if ($Built) { $Built } else { $head }
    $count = if ($from -eq $target) { 0 } else {
        # The copy's commit may not be in this checkout: then there's something new, however much.
        try { [int](Git-Says rev-list --count "$from..$target") } catch { 1 }
    }
    [pscustomobject]@{ On = $on; Target = $target; Count = $count }
}

# Puts the checkout on main at $target. Git keeps what isn't committed, or refuses and says why;
# the old branch stays as it is.
function Move-To([string] $target, [string] $on) {
    if ($on -ne $branch) {
        if (Git-Agrees rev-parse --verify --quiet "refs/heads/$branch") {
            Git-Says switch --quiet $branch | Out-Null
        } else {
            Git-Says switch --quiet --no-track -c $branch $target | Out-Null
        }
        # What a plain `git pull` follows from now on.
        Git-Says config "branch.$branch.remote" origin | Out-Null
        Git-Says config "branch.$branch.merge" "refs/heads/$branch" | Out-Null
    }
    Git-Says merge --ff-only --quiet $target | Out-Null
}

# Puts $made where $exe is. The old one stays beside it as .old, and comes back if this fails.
function Swap-In([string] $exe) {
    Copy-Item $made "$exe.new" -Force
    # On the disk before it gets its name, or a power cut leaves an empty file with it.
    $file = [System.IO.File]::Open("$exe.new", 'Open', 'ReadWrite')
    try { $file.Flush($true) } finally { $file.Dispose() }
    $old = "$exe.old"
    # Then $exe hasn't shown yet that it opens, and that one has: it's the one to go back to.
    if (Test-Path $old) { $old = "$exe.old-$([DateTime]::UtcNow.Ticks)" }
    $had = Test-Path $exe
    if ($had) { Move-Item $exe $old }
    try {
        Move-Item "$exe.new" $exe
    } catch {
        if ($had) { Move-Item $old $exe -Force }
        throw "Couldn't put the new Stremio Zen in place: $($_.Exception.Message) The one you had is back."
    }
}

if ($Check) {
    try {
        (Take-Lock).Dispose()
        $news = Find-News
    } catch {
        Write-Output $_.Exception.Message
        exit 1
    }
    if ($news.Count -eq 0) {
        Write-Output 'Stremio Zen is up to date.'
        exit 0
    }
    Write-Output "$($news.Count) new commit$(if ($news.Count -ne 1) { 's' }) on $branch."
    exit 10
}

try {
    $Host.UI.RawUI.WindowTitle = 'Updating Stremio Zen'
    $lock = Take-Lock
    $Exe = [System.IO.Path]::GetFullPath($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Exe))
    if ($Exe -eq [System.IO.Path]::GetFullPath($made)) {
        throw "This copy runs from target\update, which the build writes to. Run the one in target\release, or a copy of it elsewhere."
    }
    New-Item -ItemType Directory -Force (Split-Path $log) | Out-Null
    "Stremio Zen update from $repo, $(Get-Date -Format s)" | Set-Content $log
    $news = Find-News
    if ($news.Count -eq 0) {
        Write-Host 'Stremio Zen is up to date.'
        Start-Sleep -Seconds 3
        exit 0
    }
    $short = $news.Target.Substring(0, 8)
    Write-Host "Moving to $branch at $short..."
    Move-To $news.Target $news.On

    Write-Host 'Building Stremio Zen. The first time takes a while, later ones a few minutes. You can keep using it.'
    if (-not $env:RUSTC_WRAPPER -and (Get-Command sccache -ErrorAction SilentlyContinue)) {
        $env:RUSTC_WRAPPER = 'sccache'
        Write-Host 'Using sccache.'
    }
    # There again once all of it is built. The app goes by that when it clears up after updates.
    Remove-Item $made -Force -ErrorAction SilentlyContinue
    # Cargo's progress is on stderr, which Windows PowerShell would make errors of: cmd joins the
    # two first.
    Push-Location $repo
    try {
        $build = 'cargo build --profile update -p stremio-zen --target-dir target 2>&1'
        if ($env:ComSpec) { cmd /c $build | Tee-Object -FilePath $log -Append | Out-Host }
        else { sh -c $build | Tee-Object -FilePath $log -Append | Out-Host }
        $code = $LASTEXITCODE
    } finally {
        Pop-Location
    }
    if ($code) { throw "The build failed (cargo exit code $code). The Stremio Zen you have wasn't changed." }

    Swap-In $Exe
    Add-Content $log "Put $short in place at $Exe"
    Write-Host "Stremio Zen is updated to $short. It's there from its next start." -ForegroundColor Green
    Start-Sleep -Seconds 2
} catch {
    $why = $_.Exception.Message
    Add-Content $log "Failed: $why" -ErrorAction SilentlyContinue
    Write-Host ''
    Write-Host $why -ForegroundColor Red
    Write-Host "The full log is at $log"
    if (-not $env:STREMIO_ZEN_NO_PAUSE) { Read-Host 'Press Enter to close' }
    exit 1
}
