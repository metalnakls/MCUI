# MCUI

Standalone Fabric 26.3 client mod, requiring Mod Menu. It does not depend on Metal Shaders.

The centered title menu uses vanilla’s 200-pixel width. Singleplayer and multiplayer split the first row; mods, options, and quit each have their own full-width row. Original world and multiplayer callbacks, including multiplayer restrictions, are retained. Title-screen Realms, friends, language/accessibility shortcuts, copyright/footer text, and the Java Edition subtitle are hidden. Options still contains language, accessibility, and credits.

Existing worlds with experimental datapacks open without repeating the experimental backup confirmation. Customized-world, version-mismatch and invalid-pack prompts are retained.

Video Settings includes **Menu panorama** and vanilla **Panorama Speed**. Disabling the panorama uses a plain dark background; speed zero keeps the panorama still. The panorama switch is saved to `config/mcui.properties`; speed uses Minecraft's own settings. Minecraft supplies one panorama scene; resource packs can replace it.

With JDK 25:

```
./gradlew build
```

Mod Menu 21.0.0-beta.1 is fetched from its public Maven repository. Install `build/libs/mcui-2.jar` alongside Mod Menu and restart Minecraft. Replace the previous UI mod JAR rather than installing both. The internal mod identity remains compatible with existing launcher updates.

Manual check: title layout at different GUI scales, keyboard tab/enter navigation, all five actions, return from child screens, and panorama toggle/speed persistence after restarting. Live UI verification has not been performed by the agent.

## Rust

Press V in gameplay to switch between Survival and Creative. Rebind it in Controls.
This uses the same permissions and server confirmation as the native game mode switcher.
It leaves Adventure, Spectator, typing and debug chords alone.

The Rust edition lives under `rust/` and shares this mod's repository with the
Fabric edition. Horizon supplies native widgets and the existing world and
multiplayer flows. MCUI owns the home layout, focus, selection and scrolling.
Worlds and servers share one horizontally scrolling row of gray photo cards. Server icons fit the preview as centered squares. World thumbnails keep their wide crop. Swipe sideways, scroll the wheel anywhere on Home, or use Left and Right. During startup and after world exit, precise Mac gestures use Horizon’s hotbar conversion with the current window scale and mouse wheel sensitivity. Line wheels and discrete scrolling use the client’s processed delta. The logo stays horizontally centered with its optical center at 40% of framebuffer height. Home supplies the selection to Show My World before Horizon draws its shared menu backdrop. The stock panorama remains available when the preview is missing or disabled. The row eases toward a fractional card offset without a scrollbar. Drawing and hit testing share the last displayed position, including partial cards at both window edges. Pointer and keyboard navigation share scaled GUI coordinates. Escape or Command-comma opens Options from Home. Options includes Mods.
The green update control sits beside the centered logo during a download
and when ready. New World and Add Server share the first card. The stepped diagonal moves toward the opposite corner on hover. Both corners remain clickable. Left and Right select each action separately. Short rows center the card with the library. Longer rows open on the most recent entry. An empty library starts on New World. Home owns both lists. Saving, canceling and backing out return to the cards. Re-Create is on Edit World. The row starts at 60% of GUI height with world dates at the top right. Click a world or saved server once to open it. Enter and Return open the selected world or server. The most recent world or server is selected by default. Successful server joins append timestamps to mcui-joins.txt beside servers.dat. The row merges those timestamps with world play times. Once multiplayer is allowed and the warning is cleared, background status requests supply server descriptions, connection bars and reported player counts. Server hover replaces the count and bars with Edit and ×. Removing a saved server requires confirmation.

On macOS the game window event hook refreshes cursor visibility once when focused gameplay has captured the mouse. Horizon owns grabbing and releasing it. Check joining a server, returning from Escape and Command-comma, and switching apps and Spaces. The pointer should appear in menus and disappear during mouse look.
The date gives way to the hover controls. The hover pencil and trash icons use the game's editor and confirmation screens. The launcher owns the network, signature checks and install.

Run the layout tests with the workspace toolchain from an excluded build
directory and invoke the resulting test binary.

```sh
rustc --edition 2024 --test "../../mods/mcui/rust/src/layout.rs" -o mcui-layout-tests
./mcui-layout-tests
```

`rust/src/update.rs` reads the launcher's per-session status at most four times
per second. An explicit click arms only the version that was displayed. A
failed save cancels the request. A successful shutdown writes `apply` for the
worker, which independently checks the process exit, signature and archive.
Home shows a passive status button while checking, after detection, during
download and during verification. Current or offline sessions hide it.
The first byte changes Connecting to a download percentage. Positive progress below one percent displays <1%. The old error stays hidden while the launcher consumes a retry. Only a verified update or a retry accepts clicks. Retrying never requests a restart.

The Horizon project root is `rust/`. Its SDK module provides the view to the
title and pause screens. The injected adapter in `src/home.rs` draws using the
game atlas. The mod library owns geometry, selection and update state. All
world and server actions go through the client. A normal title screen remains
available when the package is absent.

Use `~/mcr/dev mods mcui` after building the matching SDK. In an isolated
profile, exercise both card types and confirm that keyboard shortcuts affect only
Home, and that cancelling a deletion preserves the item.

When Show My World is present, the home adapter passes the selected card identity to its preview and starts the join effect after revalidation. Rendering and capture belong to the separate mod.

### Remember LAN per world

The Rust mod records a successful LAN opt-in when the owner applies World Options.
Turning LAN off and applying clears it. Quitting and temporary friend sessions do
not change the preference. The record belongs to the local MCUI profile and uses
the save directory's creation time and file ID. A blank port stays automatic.
Guest commands require a fresh grant. On the next local join, MCUI asks Horizon
to publish once and reports failures without selecting another port.

Check the parser tests in rust/src/lan.rs. In an isolated profile, verify that
cancel leaves the preference untouched, Apply persists it across shutdown, a
different save stays private, and turning LAN off clears it. Live LAN checks
require explicit network authorization.

## Skins

Click the Home player to open the native PNG sheet on the game window.
MCUI reads and decodes the selection in the background. Swipe over the player
or right-click to cycle through recent skins. Other gestures still move the
world strip. The local history keeps 22 distinct images per profile and
compares decoded pixels instead of filenames. It accepts 64×64 and legacy
64×32 skins. Skin Customization puts Auto, Classic and Slim below Show Armor.

The top-right effects list omits ambient Regeneration I with hidden particles
and icon lasting up to a minute, as sent by Healing Campfire. The inventory
keeps the full effect list. Ordinary potions and other effects stay visible.

The client advertises `mcui:skin_v1` on join. It sends the selected image to
servers that advertise support and shares later changes to the model and
armor visibility. The server identifies the sender and passes the current
appearance to late joiners. The history and original filenames stay local.
Horizon worlds use their existing skin relay.

## Armor visibility

MCUI sends the existing per-account Show Armor choice in the high bit of
client information on the first joined tick and during play. Horizon stores the choice
and draws each player using their own received flag. No equipment changes.
Without a relay the server and proxies must forward the full skin customization byte.

Run `rustc --edition 2024 --test tools/armor.rs -o ~/mcr/target/dev/mcui-appearance-tests && ~/mcr/target/dev/mcui-appearance-tests` and build with `~/mcr/dev mods mcui`.
With two clients compare third person and the other player's view on join,
after toggling Show Armor in Skin Customization and after reconnecting.
Check that changing a skin layer preserves the armor choice.

## Riding camera

MCUI switches to rear third person when mounting a vehicle or animal. Dismounting or disconnecting restores the prior view unless the player changed it. Disable this in Options → Mods → MCUI. Check a horse and a boat with and without a manual F5 cycle. Run the tests in rust/src/ride.rs.
