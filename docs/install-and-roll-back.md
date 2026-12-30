# Install Nibla and roll back

There is no Mac in this project. GitHub's cloud Macs build the app, and [Sideloadly](https://sideloadly.io) signs and installs it from a Windows laptop.

## Before the first install

1. Install [iTunes from Apple's website](https://www.apple.com/itunes/download/win64). Sideloadly needs its USB drivers. If iTunes or iCloud came from the Microsoft Store, uninstall that copy first, because Sideloadly fails with it.
2. Install Sideloadly from [sideloadly.io](https://sideloadly.io). Other sites with similar names are not official.
3. Decide which Apple ID to use. Sideloadly is closed source and asks for the password. It says it sends the password only to Apple, but we can't check that. A second, free Apple ID keeps your main one out of it.

## Install

1. Get the `.ipa` file. Approved versions are on the [Releases page](https://github.com/Mj-style/Nibla/releases). A change under review has one at the bottom of its "iPad app" run on GitHub. Sign in to GitHub to download `ipa.zip`, then unzip it. Those files disappear after 90 days.
2. Connect the iPad by USB, unlock it and tap **Trust**.
3. Drag the `.ipa` into Sideloadly, enter the Apple ID and press **Start**.
4. On the iPad, open **Settings > General > VPN & Device Management**, tap the Apple ID and tap **Trust**.
5. Open **Settings > Privacy & Security > Developer Mode**, turn it on and let the iPad restart.
6. Open Nibla. The build code on screen should match the one in the file name.

Steps 4 and 5 are normally needed only the first time.

## Limits of a free Apple ID

- An install stops opening after 7 days. Installing again with the same Apple ID renews it.
- An iPad can hold 3 apps installed this way.
- An Apple ID can register 10 new app names in 7 days. Always use the same Apple ID for Nibla, so it counts once.

## Roll back

**iPad:** install the older version's `.ipa` from the Releases page over the newer one. Nobody has tried this yet, and the practice below will show whether the iPad allows it. Don't delete the app first, because deleting it also deletes its data.

**Chrome site:** on GitHub, open **Actions > Chrome site > Run workflow**, leave the branch on `main`, type the older version, such as `v1`, and run it. The next change to `main` puts the newest site back, so fix or undo the bad change too.

**Code:** undo the bad change with `git revert`. This adds a new change that cancels the old one, so no history is lost.

From version 3 on, notes are saved on the iPad. The test build before it already saves one trial page. An older app may not be able to read notes saved by a newer one, so each later version must check that before we rely on this.

## The practice rollback for version 1

1. After MananJ approves version 1, tag it `v1`: `git tag v1 && git push origin v1`. The tag must match the version number in the app, or the build stops.
2. Merge a small visible change, such as a different word on both screens.
3. Install that build on the iPad and open the site. Both show the new word and a new build code.
4. Roll back both to `v1` with the steps above. Both should show the old word and the old build code.
5. Undo the small change with `git revert`.
