# What only this app has, for try.ps1. $theirs is the folder of the copy from GitHub, and $own the one that belongs to the package.
# The machine has no sound card, so switching the sound is not tried.

function First { }

function Before { Set-Content "$theirs\scenes.json" '{}' -NoNewline }

function OpenSettings {
    Menu
    Photo '3 menu'
    Check 'opens the settings' (Press 'Settings')
}

function Change { }

function After { }
