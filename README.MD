# Ratagotchi

![Project screenshot](./assets/screenshot-1.png)

Take care of a cute rat living in your terminal! Feed it, play with it and take care of it.

Written in _Rust_ 🦀 and powered by _Ratatui_ 🐀!

## How to Play

On first load, a new ratagotchi is spawned. From that moment, you need to take care of it so it can grow healthy. Vitals will decay over time, even when the game is not running.

## Features

Different ways to take care of your ratagotchi:

- **Feed**: offer either cheese (tastier but fattening) or premium ratfood (more filling, less rewarding)!
- **Play**: let the ratagotchi pick a number, then guess if the second one is going to be higher or lower than it.
- **Heal**: if your ratagotchi is feeling dizzy, it probably needs some care.
- **Bath**: ratagotchis tend to poop, keep the room tidy.
- **Scold**: it's very important to keep your ratagotchi well disciplined.

## Installation

### Releases

You can grab the latest release from the [releases page](https://github.com/alessandrorosato/ratagotchi/releases) or from the sidebar of the [repository homepage](https://github.com/alessandrorosato/ratagotchi).

It will probably throw some security warnings. If you don't feel comfortable with running the binary you can build the project yourself as explained below.

### Cargo

Ratagotchi is [available on crates.io](https://crates.io/crates/ratagotchi) and thus can be installed via `cargo`!

```
cargo install ratagotchi
```

### Build

You can clone the repo and build the project on your local.

```
git clone https://github.com/alessandrorosato/ratagotchi.git
cd ratagotchi
cargo build --release
```


## ToDo

There's a bunch of stuff still missing, here's a definitely-not-exhaustive list of features I'd like to implement

### Gameplay

- [x] ~~Death conditions.~~
- [x] ~~"Win" conditions.~~
- [x] ~~Day/night cycle, sleep.~~
    - [x] ~~Light and ratagotchi reaction.~~
- [x] ~~Review all decay factors.~~
- [x] ~~Something related to low discipline.~~
- [x] ~~Actually implement dynamic bonus/malus multipliers.~~

### UI

- [x] ~~Redefine layouts to keep positioning of all elements consistent.~~
- [x] ~~Improve navigation items (maybe more square-y).~~
- [x] ~~Better bath "wave" (looks like a meatgrinder atm).~~
- [x] ~~Low health/disease cue.~~
- [x] ~~Play view:~~
    - [x] ~~Lock choice once the second number is displayed.~~
    - [x] ~~At the end of the final round, remove the frame still in Play view.~~
- [x] ~~Visual ratagotchi variants based on its weight.~~
- [x] ~~Hall of fame or cemetery for past ratagotchis.~~
- [ ] Better sleep animations.

### Misc

- [x] ~~Setup build jobs for releases.~~
- [ ] Web build.
- [x] ~~Crates.io?~~

## Roadmap

Based on the above list of features, I came up with some sort of "road to 1.0.0". 

- [x] **0.1.0** Going public with barebone release binaries.
- [x] **0.2.0** UI rework: layouts refactoring and square-ish navigation items (UI).
- [x] **0.3.0** Better bath animation and low health indicator (UI).
- [x] **0.4.0** Visual variants based on weight (UI).
- [x] **0.5.0** Discipline consequences (Gameplay).
- [x] **0.6.0** Day/night cycle (UI/Gameplay).
- [x] **0.7.0** Decay factors review (Gameplay).
- [x] **0.8.0** Bonus/malus system (Gameplay).
- [x] **0.9.0** Win conditions (Gameplay).
- [x] **1.0.0** Death conditions (Gameplay).

## Disclaimer

This project is mostly an excuse to learn and write some Rust, so it is very likely littered with unhortodox code and bad decisions. I encourage you to suggest changes in order to improve the code and expand my knowledge.