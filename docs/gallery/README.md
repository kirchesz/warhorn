# Gallery

Screenshots of Warhorn taken on 2026-12-22, after stage 5 of the [plan](../PLAN.md). Light, fog, texture scale and water level are estimates and have not been compared with the original game yet.

The models, textures and scenes in these pictures come from Mount & Blade: Warband and belong to TaleWorlds Entertainment. They are shown only to illustrate the engine and are not covered by any license of this repository.

To take a picture yourself, add `--screenshot <file.png>` to the command under it.

## A village by day

![A village by day](village-day.jpg)

`cargo run -p warhorn -- view scene village_1`

## The same village at sunset

![The same village at sunset](village-sunset.jpg)

`cargo run -p warhorn -- view scene village_1 --sunset`

## A village at night

![A village at night](village-night.jpg)

`cargo run -p warhorn -- view scene village_26 --night`

## A village in the snow

![A village in the snow](village-snow.jpg)

`cargo run -p warhorn -- view scene village_85`

## A castle in the desert

![A castle in the desert](castle-desert.jpg)

`cargo run -p warhorn -- view scene castle_44_exterior`

## A bandit lair in the steppe

![A bandit lair in the steppe](bandit-lair.jpg)

`cargo run -p warhorn -- view scene lair_steppe_bandits`

## A river below the town walls

![A river below the town walls](town-walls.jpg)

`cargo run -p warhorn -- view scene town_5_walls --entry 1`

## A town

![A town](town.jpg)

`cargo run -p warhorn -- view scene town_5_center`

## A tavern

![A tavern](tavern.jpg)

`cargo run -p warhorn -- view scene town_1_tavern`

## A horse in the model viewer

![A horse in the model viewer](horse.jpg)

`cargo run -p warhorn -- view mesh warhorse`
