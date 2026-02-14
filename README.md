# RetroArch Profile Manager

This application allows users to manage multiple sets of savegames while emulating games using RetroArch. It enables multiple independent playthroughs of a game that only supports a single save slot (like Pokemon).

The app is written in Rust and uses egui for UI. Currently only supported platforms are Linux and Steam Deck. UI navigation can be done both with mouse and keyboard and a controller.

**Note:** The application is currently in early alpha.

![Screenshot](screenshot.jpg)

## Building

Use

```sh
make bundle
```

to create a `reproman.flatpak` that then can be installed using flatpak:
```sh
flatpak install reproman.flatpak
```

## Usage 
Please make sure that the ROMs are added to steam as shortcuts using Steam ROM Manager before running the app.

If using a Steam Deck, please add the app as a non-steam game to Steam to use it in Gaming Mode.

First, you need to add the directory which contains your roms in "ROM DIRECTORY" tab. (Use L1/R1 to switch between tabs).

Make sure that the correct RetroArch instance was detected and selected in the "RETROARCH INSTANCES" tab.

Switching to "PROFILES" should trigger a scan. This could take a while as the app computes a `gxhash` for each ROM file.

If ROMs appear with the status "needs patch", please click the "Patch Steam shortcuts". This only needs to be done once.

Then simply select the game you want to manage and create, delete and switch between profiles in the menu on the right.

NOTE: Settings are saved automatically. If a rescan isn't triggered, please restart the app.
