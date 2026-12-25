# Playing Warhorn

Warhorn is an unofficial engine for Mount & Blade: Warband. It is not affiliated with TaleWorlds Entertainment, contains no game files and **requires your own copy of Warband**, which it only reads and never changes.

This is an early version. Native can be played, but much is unfinished, and saved games may stop working with the next version. Saved games of the original cannot be loaded.

## What you need

- Windows 10 or 11, 64 bit, and a graphics card with Vulkan or DirectX 12.
- Mount & Blade: Warband. Warhorn was made and tested with version 1.174 from Steam.

## Start

Unpack the archive anywhere except into the folder of the game, and open `warhorn.exe`. Windows may warn about a program that it does not know, because the programs are not signed.

Warhorn finds the Steam copy by itself. If yours is somewhere else, say where in a terminal:

```
.\warhorn.exe --game-dir "D:\Games\MountBlade Warband" play
```

`WARBAND_DIR`, a variable of the environment, does the same for good. If something is wrong, `.\warhorn_cli.exe doctor` tells what was found.

Other ways to start:

```
.\warhorn.exe play --language ru            # another language that your copy has
.\warhorn.exe play "Diplomacy 4.litdum"     # another module from the folder Modules
.\warhorn.exe --window-size 1280x960 play
.\warhorn.exe battle quick_battle_scene_1 --a swadian_knight:50 --b nord_warrior:80
.\warhorn.exe --help
```

Saved games and options are in `%APPDATA%\Warhorn`.

## Keys

| Where | Keys |
|---|---|
| Map | click to travel; hold Space to wait, Ctrl and Space to wait ten times as fast; WASD, the right mouse button and the wheel move the view; P party, I inventory, C character, N notes; Escape saves, loads and has the options |
| Scenes | WASD and the mouse; Space jumps, F talks, opens doors, mounts and picks up; Tab leaves |
| Battles | left button strikes, right button guards, moving the mouse chooses the side; the wheel changes weapons; number keys and then F1 to F7 give orders |

The key left of 1 opens a console; `help` lists its commands.
