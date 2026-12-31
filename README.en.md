English | [日本語](README.md)

# Patty

**Add a Patty, make work fun!**

Patty is freeware for Mac and Windows that turns the FM-1 and the SMC-PAD Pocket into macro pads.\
You can set shortcuts, menu commands and more on their buttons, pads, keys and knobs.

- Set actions on a screen laid out just like your device
- Actions switch automatically to match the app you are using
- The FM-1 display can show a clock, the album art of the song now playing, and more

**Website**: https://smememe.github.io/patty/ <br>
**Demo**: https://smememe.github.io/patty/demo/ (try it in your browser on a computer or iPad)

<img src="docs/images/en/01_main.png" alt="Setting actions for the FM-1" width="800">

**Contents**: [Supported devices](#supported-devices) · [System requirements](#system-requirements) · [Installation](#installation) · [How to use](#how-to-use) · [FM-1 display](#fm-1-display) · [FM-1 LED lights](#fm-1-led-lights) · [FM-1 MASTER knob](#fm-1-master-knob) · [Actions](#actions) · [Different actions for each app](#different-actions-for-each-app) · [Cheat sheet](#cheat-sheet) · [WIP Image](#wip-image-1) · [Adding and deleting devices](#adding-and-deleting-devices) · [Settings](#settings) · [Menu bar and system tray icon](#menu-bar-and-system-tray-icon) · [When Patty uses the internet](#when-patty-uses-the-internet) · [Troubleshooting](#troubleshooting) · [Uninstalling](#uninstalling) · [Problems and feedback](#problems-and-feedback) · [License](#license)

## Supported devices

| Device | What you can use | Before you start |
|---|---|---|
| M-VAVE FM-1 | 14 buttons, 27 keys and 7 knobs, with a display | **You need to install the [modified firmware for Patty](https://github.com/smememe/fm1-macropad-patch/blob/main/README.md) first** |
| M-VAVE SMC-PAD Pocket | 16 pads | Nothing. Just connect it |

- Connect either device with a USB cable
  - Charge-only cables do not work. Use a cable that also carries data
  - Bluetooth and wireless USB dongles have not been tested
- You can install Patty and try setting actions and other features even without a device

### If you use an FM-1

- An FM-1 does not work with Patty as purchased
- **If your FM-1 has ever had firmware V16, do not install the modified firmware for Patty**
  - Always check the conditions and the steps in the [guide to the modified firmware](https://github.com/smememe/fm1-macropad-patch/blob/main/README.md)
- What you can use depends on the version of the modified firmware
  - **v1.1.0**: buttons, keys and knobs only
  - **v2.0.0 or later**: the display can show a clock and images
  - **v2.1.0 or later**: the LED lights are also available
  - **v2.3.0 or later**: you can also use the MASTER knob to adjust the display or the cheat sheet
- The modified firmware may be updated along with new features in Patty
  - Updating gives you new features and fixes
  - The features you already have keep working if you do not update
- The MASTER knob at the upper left adjusts the FM-1 display or the cheat sheet
  - See [MASTER knob](#fm-1-master-knob) for details
  - You cannot set other actions on the MASTER knob
- With the modified firmware, the FM-1 no longer works as a synthesizer
  - Installing the official firmware (V15) restores it to its original state
- This is an unofficial modification
  - If it fails, the FM-1 may stop working. It may also void the manufacturer's warranty
  - Do this at your own risk, and do not contact the manufacturer about the modification

Depending on the firmware of the connected FM-1, one of these messages appears at the top of the window.

| Message | Meaning |
|---|---|
| The modified firmware for Patty is needed | The FM-1 has the official firmware. Click [Open the guide] to check the conditions and the steps |
| New firmware is available | <ul><li>The FM-1 has an older version of the modified firmware for Patty</li><li>Update it to use the new features</li><li>The features you already have keep working if you do not update</li></ul> |
| This FM-1 isn't supported | The FM-1 has firmware V16. Do not install the modified firmware for Patty |

## System requirements

| | Supported | Tested on |
|---|---|---|
| Mac | macOS 13 or later, Apple silicon (M1 or later). Intel Macs are not supported | macOS 26 |
| Windows | Windows 10 / 11 (64-bit) | Windows 11 (in Parallels on a Mac) |

Patty is available in English and Japanese. If your computer is set to Japanese, it starts in Japanese. Otherwise, it starts in English. You can change the language in [Settings](#settings).

## Installation

### Mac

1. Download [`Patty-Mac.dmg`](https://github.com/smememe/patty/releases/latest/download/Patty-Mac.dmg)
2. Open the downloaded file and drag Patty to the Applications folder
3. Open Patty. If it asks for Accessibility permission, turn on Patty in [System Settings > Privacy & Security > Accessibility]

Without this permission, Patty cannot send keys and clicks to other apps.

### Windows

1. Download [`Patty-Windows-setup.exe`](https://github.com/smememe/patty/releases/latest/download/Patty-Windows-setup.exe) and open it
2. Patty is not digitally signed, so you may see a warning
   - If it says “Windows protected your PC”, click [More info], then [Run anyway]
   - If it says “Publisher: Unknown Publisher”, click [Run]
3. Follow the steps on the screen. You do not need administrator rights

To use Patty without installing it, download [`Patty-Windows-portable.zip`](https://github.com/smememe/patty/releases/latest/download/Patty-Windows-portable.zip).

Always download Patty from this GitHub page. Copies of Patty on other sites are not distributed by the author.

## How to use

1. Connect your device with a USB cable. The FM-1 and the SMC-PAD Pocket are already added
2. Click a button or a knob on the screen
3. Choose an action in the panel on the right and set it

- At first, all buttons and knobs are empty
- For actions you want to use in a certain app, add [a profile for that app](#different-actions-for-each-app) first, then set the actions there
  - Actions set in [Default] are not carried over to the profiles for apps
  - [Default] cannot be used as the source when you copy a profile

We recommend starting with the commands you use most.

| Where | Examples |
|---|---|
| Buttons | Undo, redo, save, flip horizontally, fit to screen, new layer |
| Long press | Commands you use less often (export, merge layers and so on) |
| Knobs | Brush size, zoom, canvas rotation, computer volume |

- Your settings are saved automatically
- When you press a button on a connected device, that button is also selected on the screen
  - This does not happen while you are typing or setting a shortcut
- Patty works differently while its own window is in front
  - The cheat sheet shows the profile selected on the screen
  - Only the volume, song, sound effect, memo and WIP Image actions set in that profile run

### Setting a button

| Item | Description |
|---|---|
| Name | The name shown on the button (up to 20 characters). You can color the text |
| Icons | <ul><li>Choose from 279 built-in icons. For now, searching for icons works best in Japanese</li><li>You can also use app icons</li><li>You can also use images on your computer (PNG or JPEG, up to 20 MB and 5000 px on each side)</li></ul> |
| Clear the name and icon | Click [×] to the right of the name to clear both at once |
| Long press | You can set an action separate from the tap. On a button with a long press, the tap action runs when you lift your finger |
| Try it | <ul><li>Runs the action once</li><li>Mouse actions and macros run after 5 seconds. Bring the app you want to use to the front in the meantime</li><li>While Patty is in front, you can cancel with the Esc key</li><li>[Try it] is not available for shortcuts and text</li></ul> |

#### Coloring a name

Select part of a name and color it to make it stand out like a label. This helps you tell buttons with similar names apart.

| Choosing a color | How it looks on buttons |
|---|---|
| <img src="docs/images/en/15_name_color.png" alt="Choosing a color for the text of a name" width="280"> | <img src="docs/images/en/16_name_color_buttons.png" alt="Buttons with colored names" width="183"> |

- Click [+] to choose any color. Recently used colors are also shown
- Click [×] to clear the color
- You can color one part of each name

#### What you can do with a right-click

- Copy and paste
  - You can also paste into another profile or device
  - Choose [Paste as long press] to set the copied action as a long press
  - Some things cannot be pasted
    - You cannot paste between knobs and buttons, keys or pads
    - A button with a menu action can only be pasted into a profile for the same app
- [Clear all]

#### Swapping actions

- Turn on [Swap] at the upper right to swap actions by dragging
- Click [Done] to finish
- **To swap whole buttons**: drag a button onto another button and release it
- **To move only the tap or only the long press**
  1. Before moving the button, hold it for about 1 second. It splits into an upper and a lower half. Still holding, move up or down to choose the half to move
  2. Drop it on another button to set it on the same half
     - If you hold it over the button for about 1 second, that button also splits, and you can choose which half to drop the action on
       - This also lets you move a tap action to the long press of another button
     - If there is already an action there, the two are swapped
- **Buttons where it cannot be set**: a “not allowed” mark appears when you drag over them
  - Wait there for about 2 seconds to see a message that explains why
  - An action set to [Hold while the button is pressed] cannot be used together with a long press, so it sometimes cannot be set
- While [Swap] is on, you can still click a button or knob and set it in the panel on the right as usual

#### Undo

- You can undo the last [Clear all], paste or swap with ⌘Z / Ctrl+Z
- Redo it with ⇧⌘Z / Ctrl+Y

#### List of actions

Click the button at the upper left to open a list of the actions you have set.

<img src="docs/images/en/05_list.png" alt="The list of actions" width="800">

### Setting a knob

<img src="docs/images/en/action_knob.png" alt="The panel for a knob" width="280">

You can set different actions for right turns and left turns.

- **Actions you can set**
  - [Shortcut], [Menu], [Mouse] and [Volume]
  - Knobs have no long press
- **Swap right and left**: a button swaps the actions set for right and left turns

## FM-1 display

- Once you have connected an FM-1 with firmware v2.0.0 or later, [DISPLAY SETTINGS] appears
- Click it to open [Display settings], where you choose what the FM-1 display shows

<img src="docs/images/en/02_display.png" alt="Display settings" width="700">

### Settings for the whole display

These are at the top of the window. They apply to the whole display, whatever it shows.

| Item | Choices |
|---|---|
| Font | Round, Sans, Pixel |
| Brightness | 100%, 50%, 25%, OFF |

The FM-1 display also turns off when you quit Patty, when your computer's screen turns off, and when the computer goes to sleep (with firmware v2.0.0, it dims instead).

### What the display shows

- Choose what to show in three places: the top bar, the middle and the bottom bar
- You cannot show the same thing in two places

#### Top and bottom bars

| Content | Description |
|---|---|
| App name (top bar only) | Shows the name of the app you are using. For apps without their own profile, it shows [Default] |
| Date and time | Choose 24-hour or 12-hour time, and Japanese or English for the day of the week |
| Song title | Shows the title of the song now playing. Emoji cannot be shown |
| None | Shows nothing |

#### Middle

| Content | Description |
|---|---|
| Clock | Choose 24-hour or 12-hour time, and Japanese or English for the date |
| Calendar | Choose whether weeks start on Sunday or Monday, and Japanese or English for the days of the week |
| Image | You can add up to 5 PNG or JPEG images. The center of each image is cropped to a square |
| Album art | Shows the album art of the song now playing |

- You can choose the size of images and album art. [Fit] fits them between the top and bottom bars, and [Fill] uses the whole display
- If you already have 5 images, dragging another image onto the preview replaces the selected one

| Clock | Calendar |
|---|---|
| <img src="docs/images/en/17_display_clock.png" alt="A clock on the display" width="280"> | <img src="docs/images/en/18_display_calendar.png" alt="A calendar on the display" width="280"> |

### About album art

| | Spotify | Apple Music |
|---|---|---|
| Mac | Yes | Yes |
| Windows | Yes | No |

**On a Mac, album art is not shown for songs saved on your computer (local files) that you play in Spotify.** The title is shown, but a picture of a record appears in place of the album art.

- Spotify does not let other apps get the album art or the location of local files
- To avoid accessing your local files, Patty does not plan to support album art for them

In the Music app on a Mac, album art is also shown for songs you imported yourself, as long as the song contains it.

## FM-1 LED lights

- On an FM-1 with firmware v2.1.0 or later, you can use the LED lights of the buttons and keys
- Once you have connected it, [LED lights] appears under [Buttons] in Settings

| Choice | How they light up |
|---|---|
| OFF | They stay off (default) |
| PUSH (gray circle) | They light up dimly only while pressed |
| PUSH (white circle) | They light up brightly only while pressed |
| ON | They are always dimly lit, and the button or key you press lights up brightly |

- The harder you press a key, the brighter it lights up
- The knobs have no LED lights
- The LED lights also turn off when you quit Patty, when your computer's screen turns off, and when the computer goes to sleep

## FM-1 MASTER knob

- On an FM-1 with firmware v2.3.0 or later, you can turn the MASTER knob to adjust the FM-1 display or the cheat sheet
- Click MASTER in the Patty window and choose one of the following

<img src="docs/images/en/action_master.png" alt="The panel for the MASTER knob" width="280">

| | Item | Turn left ↔ turn right |
|---|---|---|
| Display | Brightness | OFF, 25%, 50%, 100% |
| Display | What it shows | Clock, calendar, image, album art |
| Display | Bar (default) | <ul><li>No bars, top bar only, top and bottom bars</li><li>If you use only one bar, there are two steps: without it and with it</li></ul> |
| Cheat sheet | Size | Smaller ↔ larger. Applies only to the FM-1 cheat sheet |
| Cheat sheet | Opacity | 20% ↔ 100%. Applies only to the FM-1 cheat sheet |

- Check [OFF] if you do not use it
- Connecting the FM-1 changes nothing by itself. The change happens when you turn the knob

## Actions

When you select a button, the kinds of actions appear in the panel on the right.

<img src="docs/images/en/action_choose.png" alt="Choosing an action" width="280">

| Name | What it does |
|---|---|
| Shortcut | Sends a key combination |
| Menu | Runs a menu item of an app (only in profiles for apps, on a Mac) |
| Mouse | Clicks at a saved position or at the current pointer position |
| Text | Types the text you set |
| Open | Opens an app, file, folder or URL |
| Macro | Runs the actions above and waits, in order |
| Memo | Shows a small memo on top of all apps |
| WIP Image | Adds frames and stamps to art and other images you want to post, then exports them |
| Music | Plays and controls songs, plays sound effects, and changes the computer volume |

### Shortcut

<img src="docs/images/en/action_key.png" alt="The panel for a shortcut" width="280">

- Click the box and press the key you want to set
  - You can also set a modifier key such as ⌘ or Shift by itself
  - To stop without setting a key, click the box again
    - Esc is set as the Esc key
- After setting a key, you can add or change modifiers such as ⌘ and Ctrl with the row of buttons below
  - macOS and Windows respond right away to some shortcuts, such as ⌘Tab and Win+D. For these, set only Tab or D first, then add the modifier
- Turn on [Hold while the button is pressed] to keep the key held down for as long as you press the button (it does not repeat)
  - You cannot set a long press on a button that has this turned on

### Menu

<img src="docs/images/en/action_menu.png" alt="The panel for a menu item" width="280">

- Choose from a list of the app's menu items. You can also search it
- This is only available in profiles for apps, on a Mac. You cannot choose it in [Default] or on Windows

### Mouse

<img src="docs/images/en/action_mouse.png" alt="The panel for a mouse click" width="280">

- Choose a left, right or middle click. You can also set a double-click
- Click [Set the click position] to save where the pointer is 5 seconds later (in screen coordinates)
  - If you do not set a position, it clicks at the pointer position when the action runs
  - The position is saved as the distance from the upper left of the monitor
    - If there is no monitor with the same resolution as when you saved the position, it does not click
- After the click, the pointer stays at that position

### Text

<img src="docs/images/en/action_text.png" alt="The panel for text" width="280">

- You can enter up to 100 characters
  - Line breaks are allowed
    - On Windows, each line break is sent as the Enter key. Be careful with apps that send a message when you press Enter: the message may be sent partway through
- Click [+ Date and time] to add the date or time. This is handy for file names and work logs
  - The date and time at the moment the action runs are entered
  - Example: `sketch_{yyyy}{MM}{dd}` → `sketch_20261224`

### Open

<img src="docs/images/en/action_open.png" alt="The panel for opening something" width="280">

- Choose [App or file], [Folder] or [URL]
- URLs open in your default browser

### Macro

<img src="docs/images/en/action_macro.png" alt="The panel for a macro" width="280">

- You can set up to 10 steps. They run in order from the top
  - The steps you can use are Shortcut, Menu, Mouse, Text, Open and Wait
  - Drag the steps to change their order
- Each [Wait] can be up to 60 seconds
  - If a step does not work because the app cannot keep up, add a wait before it
- A running macro stops in these cases
  - When you press the same button again
    - The Esc key does not stop it
  - When you switch to another app, if the macro is in a profile for an app
    - After an [Open] or mouse step has run, switching apps does not stop it
  - When a Patty window other than the memo or cheat sheet is in front as the next step is about to run, in any profile
  - When you disconnect the device you started it from

### Memo

<img src="docs/images/en/action_memo.png" alt="The panel for the memo" width="280">

| Mac | Windows |
|---|---|
| <img src="docs/images/en/09_memo_mac.png" alt="The memo on a Mac" width="360"> | <img src="docs/images/en/10_memo_win.png" alt="The memo on Windows" width="360"> |

- It appears on top of all apps
- Press the button to show it, and press it again to hide it
- You can enter up to 200 characters. What you type is saved automatically
- Change the text size with ⌘ / Ctrl and “+” or “-”

### WIP Image

<img src="docs/images/en/action_wip.png" alt="The panel for WIP Image" width="280">

- Press the button to open the WIP Image window. See [WIP Image](#wip-image-1) for how to use it

### Music

Switch between [Song], [Sound effect] and [Volume] at the top.

#### Song

<img src="docs/images/en/action_song.png" alt="The panel for a song" width="280">

- The buttons at the top are previous song, play / pause, next song, shuffle and repeat
  - Shuffle and repeat are only available on a Mac
  - Repeat turns repeating all songs on or off
- To play a certain song, choose [Spotify] or [Apple Music]
  - **Spotify**: paste the link to a song, album or playlist
    - To get the link, right-click the song or other item in Spotify and copy it from [Share]
    - Songs saved on your computer (local files) cannot be set
  - **Apple Music** (Mac only): search for songs and playlists in the Music app by name and choose one
  - Press the same button again to pause
- Click [Song now playing] to set the song that is playing (Mac only)
- If your Mac asks whether Patty may control Spotify or Music, allow it

#### Sound effect

<img src="docs/images/en/action_sound.png" alt="The panel for a sound effect" width="280">

- There are 10 sound effects, including Ode to Joy, Wedding March, Fanfare, Drum roll and Clap
- While [Listen] is on, a sound effect plays when you choose it
- The volume setting is shared by all sound effects

#### Volume

<img src="docs/images/en/action_volume.png" alt="The panel for the volume" width="280">

- Changes the volume of your computer. [Up] raises it, [Down] lowers it, and [Mute] turns mute on or off
- You can also set it on a knob ([Mute] is for buttons only)

## Different actions for each app

Open the [Default] menu at the top of the window and choose [+ Add a profile for an app…] to set actions that only work while you are using that app.

<img src="docs/images/en/12_profile_add.png" alt="Adding a profile" width="800">

- Choose from the list of running apps
  - If the app is not in the list, choose [Choose another app…]
- If you already have a profile for another app, choose [Start empty] or [Copy a profile]
  - [Copy a profile] copies the actions of a profile for another app
    - [Menu] actions differ from app to app, so they are not copied to a different app
- Profiles switch automatically to match the app you are using
  - Apps without their own profile use [Default]
  - In a profile for an app, buttons with nothing set do nothing
    - They do not use the actions in [Default]
- If the name of an app changes, the profile set for the old name stops working
  - This happens with apps that have the version in their name, such as Photoshop on a Mac
  - When you add a profile for the new name, choose [Copy a profile] to carry over the actions, including [Menu] actions
- To delete a profile, open it, then open the menu with the app's name and choose [Manage profile]
  - Deleted actions cannot be restored

## Cheat sheet

See the actions you have set, laid out just like your device.

### Showing it on the screen

- Turn on [Cheat sheet] at the upper right to show a window shaped like your device
  - You can also turn it on or off for each device from the [icon in the menu bar (system tray on Windows)](#menu-bar-and-system-tray-icon)
- What it shows switches to match the app you are using

#### FM-1

<img src="docs/images/en/07_float_fm1.png" alt="The FM-1 cheat sheet on the screen, with album art in the display area" width="600">

- The display area can show the same clock, album art and so on as the FM-1 display
  - This is off by default. Right-click the cheat sheet and choose [Turn on the display] to show it

#### SMC-PAD Pocket

<img src="docs/images/en/08_float_smc.png" alt="The SMC-PAD Pocket cheat sheet on the screen" width="360">

- Drag it to move it
- Drag the lower-right corner to change its size
- It keeps its position and size the next time you show it

Right-click it for these settings.

| Item | Description |
|---|---|
| Opacity | 20–100%. You can set it for each device |
| Click to run actions | Lets you run actions by clicking the buttons on the cheat sheet. This works even without a device |
| Turn on the display (FM-1 only) | Shows what is on the FM-1 display on the cheat sheet too |
| Always on top | When this is off, the cheat sheet can go behind other windows like any normal window |

While [Click to run actions] is on, what happens depends on where you click.

| Where | What a click does |
|---|---|
| A button that also has a long press | The upper half runs the tap action, and the lower half runs the long press action |
| A knob | The right side runs the right turn action once, and the left side runs the left turn action once. You can also drag a knob to move the cheat sheet |

If you have two or more devices, you can also choose which one to show.

### Printing it or saving it as an image

- Open the menu named [Default] or after the app, and choose [Export a cheat sheet…]
- Switch between [Cheat sheet] and [Labels] at the top
- You can print either one or save it as a PNG image

#### Cheat sheet

<img src="docs/images/en/03_cheatsheet.png" alt="Exporting a cheat sheet" width="800">

- Paper sizes are A4, B5, A5 and Postcard. You can choose color or black and white
- You can also save just the device as an image with a transparent background

#### Labels

<img src="docs/images/en/13_label.png" alt="Exporting labels" width="800">

- These are actual-size labels to stick on the buttons. There are no labels for knobs
- Paper sizes are A4 and Postcard. You can choose color or black and white, and button-shaped or square labels

## WIP Image

- Make images with frames and stamps from art and other work you want to post on social media
- Set the [WIP Image] action on a button, then press that button to open it

<img src="docs/images/en/04_wip.png" alt="The WIP Image window" width="500">

### Settings for the whole image

| Item | Description |
|---|---|
| Shape | Square, Portrait (9:16) or Landscape (16:9). Choose it at the top of the window |
| Style | <ul><li>Simple, Cute or Vivid</li><li>Choose it at the bottom of the window</li><li>This changes the frame and the available stamps together</li></ul> |
| Colors | Each style has 3 sets of colors to choose from |

These are the sizes of exported images (px).

| Shape | PNG and PSD | JPEG and clipboard |
|---|---|---|
| Square | 1500×1500 | 1000×1000 |
| Portrait | 1080×1920 | 675×1200 |
| Landscape | 1920×1080 | 1200×675 |

### What you can add

| Content | Description |
|---|---|
| Image | <ul><li>Drag an image in, or click the middle to add one</li><li>You can also copy a screenshot or other image and paste it with ⌘V / Ctrl+V</li><li>PNG and JPEG, up to 20 MB and 5000 px on each side</li></ul> |
| Text | <ul><li>The date and your account name are there from the start</li><li>You can add other text</li><li>Double-click text to edit it</li></ul> |
| Text font and color | <ul><li>Choose them from the lists above the image</li><li>You can also drag a font onto the image to add text</li><li>There are 8 fonts, but Japanese text looks the same in all of them</li></ul> |
| Stamps | Each style has its own stamps |
| Frame | <ul><li>There is a frame from the start</li><li>Select the frame and click [×] to delete it</li><li>To add it again, click the frame at the start of the list of stamps</li></ul> |

You can move, resize and rotate images, text and stamps.

### Copying to the clipboard

- Click the copy button to the left of [Export], or press ⌘C / Ctrl+C, to copy the finished image to the clipboard
- You can paste it straight into a social media post

### Undoing changes

| What to do | Description |
|---|---|
| Undo | <ul><li>Press ⌘Z / Ctrl+Z to undo</li><li>Add Shift to redo</li><li>Changing the shape, style or colors, and replacing the image, cannot be undone</li></ul> |
| Reset the layout | <ul><li>Click the arrow button at the top of the window to put the text, stamps and frame back in their original layout</li><li>The image goes back to the position and size it had when you added it</li><li>You can undo this with ⌘Z / Ctrl+Z</li></ul> |
| Delete the image | <ul><li>Select the image and click [×]</li><li>You can undo this with ⌘Z / Ctrl+Z</li><li>Once you add another image, you cannot go back to the previous one</li></ul> |

### Export

- You can save as PNG, JPEG or PSD
- PSD files keep their layers, so you can adjust them in other apps

## Adding and deleting devices

- Click [+] at the top of the window to add a device
  - You can set up two or more SMC-PAD Pockets separately
- When you connect a device you have not added, Patty asks “Add this device to Patty?”
  - If the message does not appear, press a button on the device
  - If you choose [Cancel], you can still add the device later with [+]
- Click […] next to the name of a device to do the following
  - Change its color
    - Matching the color of the real device makes it easier to recognize
  - Rename it
  - Delete it
    - You cannot delete the only device
    - If you add a deleted device again, the actions it had are restored
- If you change the note numbers of the SMC-PAD Pocket in the official app, Patty may tell you that the note numbers have changed
  - Choose [Set again] and press Pad 1

## Settings

- Click the gear at the upper right, or press ⌘, / Ctrl+,
- You can also choose [Settings…] from the icon in the menu bar (system tray on Windows)

<img src="docs/images/en/06_settings.png" alt="Settings" width="380">

### Language, startup and devices

| Item | Description |
|---|---|
| Language | Choose English or Japanese. Patty restarts when you change it. Any WIP image you have not exported is lost |
| Open at login | Opens Patty automatically when you log in to your computer |
| Show in the Dock (Mac only) | When this is off, the icon appears only in the menu bar |
| Always ask before adding a device | When this is off, Patty does not ask again the next time you connect a device you chose not to add |

### Buttons

| Item | Description |
|---|---|
| Always ask before clearing an action | If you chose [Don't ask again] in the message, you can turn it back on here |
| Long press | <ul><li>Sets how long you have to press for a long press, from 0.15 to 2.0 seconds</li><li>The default is 0.35 seconds. Click [Default (0.35)] to go back to it</li><li>If your taps are recognized as long presses, make it longer</li><li>If you want long presses to respond sooner, make it shorter</li></ul> |
| LED lights | Choose how the buttons and keys of the FM-1 light up. See [FM-1 LED lights](#fm-1-led-lights) for details |

### Other settings

| Item | Description |
|---|---|
| Name on WIP images | If you enter your account name here, it is added automatically when you make a WIP image |
| Back up all settings | Exports or imports your actions, devices and other settings all at once. See [Moving and backing up your settings](#moving-and-backing-up-your-settings) for details |
| Check for updates | Checks whether there is a newer version |

### Developer

| Item | Description |
|---|---|
| Show input log | Shows the signals from your device and the actions that ran. If a button does nothing, you can check here whether its signal arrives |
| FM-1 firmware | Shows the firmware number of the connected FM-1. For v2.3.0, it is “FM-1_231” |

### Moving and backing up your settings

- **To export**: click [Export…] under [Back up all settings] in Settings to save your settings as one file
  - It includes your actions, devices, FM-1 display, memo and more
- **To move to another computer**: choose [Import…] in Patty on the other computer
- [Open at login], the language and some display settings are not included
- Importing replaces your current settings with those in the file, and Patty restarts
  - Any WIP image you have not exported is lost
  - Up to 3 earlier sets of settings are backed up automatically
    - To restore one, choose the backup from [Import…]
- Key names and app names differ between Mac and Windows
  - Some actions do not work with settings made on the other system
- The exported file also contains personal information, such as the text of your memo and your account name
  - As a rule, do not share it with others, and only import files you exported yourself

### Updates

- Patty checks for a newer version automatically when it starts and once a day
- If there is one, a mark appears on the settings button and on the icon in the menu bar (system tray on Windows)
- Nothing is downloaded until you click the button

## Menu bar and system tray icon

Patty keeps running in the menu bar (system tray on Windows) after you close its window. You can do the following from the menu of the icon.

| Item | Description |
|---|---|
| Open Patty | Opens the Patty window |
| Settings… | Opens [Settings](#settings) |
| Show the cheat sheet | Turns the cheat sheet on or off for each device |
| How to use | Opens the guide |
| Report a problem or send feedback… | Opens the report form |
| Quit Patty | Quits Patty |

## When Patty uses the internet

Patty connects to the internet only for the following.

- **Updates**: to check for the latest version and download it
- **Spotify album art** (Mac only): to get the album art shown on the FM-1 display from Spotify

Patty never sends your actions, the text of your memo or the images you add to WIP Image anywhere.

## Troubleshooting

### Connecting, starting and updating

| Problem | What to do |
|---|---|
| Patty is still running after you close the window | <ul><li>Patty keeps running in the menu bar (system tray on Windows) after you close its window</li><li>To quit it, choose [Quit Patty] from that icon</li></ul> |
| It says “This device isn't connected”, or the dot on the tab does not turn green after you connect the device | <ul><li>Check that the cable is not charge-only</li><li>On Windows, Patty may not be able to connect while the manufacturer's official app or a music app is using the device</li><li>If so, quit those apps</li></ul> |
| Updating fails with a message that you do not have permission to close Patty (Windows) | Quit Patty, then open the installer again. Your settings are kept |
| MIDI devices do not work in another music app or in MIDI Suite (Windows) | They may not work at the same time as Patty. Quit Patty while you use them |

### Actions

| Problem | What to do |
|---|---|
| Keys and clicks are not sent (Mac) | In [System Settings > Privacy & Security > Accessibility], turn Patty off, then on again |
| Keys and clicks are not sent (Windows) | Patty cannot send them to apps started with [Run as administrator]. Quit the app and open it without administrator rights |
| A single-letter shortcut does not work | Some apps ignore these shortcuts while Japanese input is on. Switch to alphanumeric input |
| Nothing happens when you press a button | Check that an action is set on that button in the profile for the app you are using |
| It clicks in the wrong place | If you moved a window or palette, or disconnected a monitor, set the click position again |
| A key stays pressed | Press that key once on your keyboard and release it |

### FM-1

| Problem | What to do |
|---|---|
| The FM-1 does not respond when you connect it | Check that the modified firmware for Patty is installed |
| The FM-1 display shows nothing | Check that the modified firmware for Patty is v2.0.0 or later, and that the brightness in [Display settings] is not OFF |
| The FM-1 display stays dark after your computer wakes from sleep | Unplug the USB cable of the FM-1 and connect it again |

### SMC-PAD Pocket

| Problem | What to do |
|---|---|
| The pads of the SMC-PAD Pocket are very bright | This is the factory setting, and Patty cannot change it. You can change it in the manufacturer's official app, MIDI Suite |
| A pad of the SMC-PAD Pocket works as a different button | If you changed the note numbers of the pads, set them to consecutive numbers in order |

## Uninstalling

If [Open at login] is on, turn it off in Patty's settings first.

### Mac

1. Quit Patty and move it from the Applications folder to the Trash
2. To delete your settings too, choose [Go > Go to Folder…] in Finder, open `~/Library/Application Support/com.smememe.patty`, and move that folder to the Trash

### Windows

1. Quit Patty and uninstall it from [Settings > Apps > Installed apps] ([Apps & features] on Windows 10)
2. To delete your settings too, enter `%APPDATA%\com.smememe.patty` in the address bar of File Explorer, and delete that folder

## Problems and feedback

- Use the [report form](https://smememe.github.io/patty/feedback.html?lang=en)
- If you open it from [Report a problem or send feedback…] in the Patty menu, your system and the version of Patty are filled in automatically
- If you have a GitHub account, you can also use [GitHub](https://github.com/smememe/patty/issues)
- Patty is made by one person, so it may take time to respond, and not every request can be met
- Messages sent with the form cannot be answered
  - If you need a reply, please use GitHub

### Help improve the English

Corrections to the English text are always welcome. If anything in the app or on this page sounds unnatural or is hard to understand, please report it using the [report form](https://smememe.github.io/patty/feedback.html?lang=en) or [GitHub](https://github.com/smememe/patty/issues). A suggested wording is helpful, but not required.

## License

Patty is freeware. There are no in-app purchases or ads, and you can use it for personal or commercial work.

- You may not modify or reuse Patty to distribute or sell a similar app
- If you distribute any other modified version, do not use the Patty name, icon, logo or character artwork
- The names and looks of the devices belong to their manufacturers and are not covered by this license
- The sound effects were made for Patty. Ode to Joy (Beethoven) and Wedding March (Mendelssohn) are compositions in the public domain
- By sending code (a pull request), you agree that it may be used under Patty's license
- Patty is provided without any warranty. The author is not liable for any damage caused by using it

**Please do not extract, repost, edit, recolor, or otherwise use the Patty name, icon, logo, or character artwork (the burger bun and the pickle slice).** They are not covered by the PolyForm Shield License. All rights reserved.

[PolyForm Shield License 1.0.0](LICENSE) © 2026 smememe\
Licenses of the open source software and other materials used: [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md)

Patty is not affiliated with M-VAVE or SINCO INTELLIGENT TECHNOLOGY CO., LTD.\
Company and product names are trademarks or registered trademarks of their respective owners.

## For developers

```bash
npm install
npm run dev
npm test
```

## From the author

I made Patty because I love macro pads. I hope it helps you with your creative work.
