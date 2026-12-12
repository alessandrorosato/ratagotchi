use std::{io, sync::mpsc, thread, time::Duration};

use chrono::{DateTime, Duration as ChronoDuration, Utc};
use log::{error, info};
use ratatui::{
    DefaultTerminal, Frame,
    crossterm::{
        self,
        event::{Event, KeyCode, KeyEvent},
    },
};
use serde::{Deserialize, Serialize};

use crate::{
    config::{
        GAME_AUTOSAVE_FREQUENCY, GAME_CATCHUP_CHUNK_TICKS, RATAGOTCHI_ACTIVITY_DURATION,
        RATAGOTCHI_BIRTH_WEIGHT_RANGE, RATAGOTCHI_BONUS_HEALTH_THRESHOLD, RATAGOTCHI_BONUS_MIN,
        RATAGOTCHI_DECAY_FACTOR_DISCIPLINE, RATAGOTCHI_DECAY_FACTOR_ENERGY,
        RATAGOTCHI_DECAY_FACTOR_HAPPINESS, RATAGOTCHI_DECAY_FACTOR_HEALTH,
        RATAGOTCHI_DECAY_FACTOR_HUNGER, RATAGOTCHI_DECAY_FACTOR_POOP, RATAGOTCHI_DECAY_NEGLECT_CAP,
        RATAGOTCHI_ENERGY_COST_OVEREAT, RATAGOTCHI_ENERGY_COST_PLAY,
        RATAGOTCHI_ENERGY_DROWSY_THRESHOLD, RATAGOTCHI_ENERGY_EXHAUSTED_THRESHOLD,
        RATAGOTCHI_FITNESS_CHANGE_L, RATAGOTCHI_FITNESS_CHANGE_S,
        RATAGOTCHI_FITNESS_DECAY_INTERVAL, RATAGOTCHI_RECOVERY_FACTOR_ENERGY,
        RATAGOTCHI_REFUSAL_DISCIPLINE_COST, RATAGOTCHI_REFUSAL_MAX_CHEESE,
        RATAGOTCHI_REFUSAL_MAX_MEDICINE, RATAGOTCHI_REFUSAL_MAX_RATFOOD,
        RATAGOTCHI_REFUSAL_THRESHOLD, RATAGOTCHI_RETIREMENT_AGE, RATAGOTCHI_SLEEP_DECAY_MULTIPLIER,
        RATAGOTCHI_STARVATION_HEALTH_DAMAGE, RATAGOTCHI_STAT_MAX_VALUE, RATAGOTCHI_STAT_MIN_VALUE,
        RATAGOTCHI_STAT_SATED_THRESHOLD, SECONDS_PER_DAY, STAT_INCREASE_FOOD_CHEESE,
        STAT_INCREASE_FOOD_RATFOOD,
    },
    minigame::{MiniGame, MiniGamePick},
    ui::{GameView, RenderStats},
    utils::{get_storage_folder, human_friendly_time_delta},
};

#[derive(Debug, Default)]
pub struct Game {
    exit: bool,
    pub state: GameState,
    pub active_view: GameView,
    pub highlighted_tab: GameView,
    pub tick_progress: usize,
    pub ratagotchi: Ratagotchi,
    pub activity_ticks: usize,
    pub choice: Choice,
    pub stats_screen: RenderStats,
    pub is_action_over: bool,
    pub mini_game: MiniGame,
    is_mini_game_running: bool,
    pub main_menu_index: MainMenuIndex,
    pub main_menu_popup: bool,
    pub is_navigation_hidden: bool,
    pub is_refusing: bool,
    pub hall_of_fame: Option<Vec<Ratagotchi>>,
    pub hall_of_fame_index: usize,
    pub can_load: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ratagotchi {
    pub hunger: f32,
    pub health: f32,
    pub happiness: f32,
    pub discipline: f32,
    pub birth_weight: f32,
    pub weight: f32,
    fitness: Fitness,
    pub poop: f32,
    pub birth: DateTime<Utc>,
    pub age: f32,
    pub last_update: DateTime<Utc>,
    #[serde(default = "default_energy")]
    pub energy: f32,
    #[serde(default)]
    pub is_asleep: bool,
    #[serde(default)]
    pub is_dark: bool,
    pub is_over: Option<GameOver>,
}

fn default_energy() -> f32 {
    RATAGOTCHI_STAT_MAX_VALUE
}

enum RatagotchiStats {
    Hunger,
    Health,
    Happiness,
    Discipline,
    Poop,
    Energy,
}

#[derive(Debug, Default, PartialEq)]
pub enum GameState {
    #[default]
    Menu,
    CatchingUp,
    Running,
    Exiting,
    HallOfFame,
}

#[derive(Debug, Default, PartialEq)]
pub enum Choice {
    #[default]
    Top,
    Bottom,
}

#[derive(Debug, PartialEq)]
pub enum ChoiceDirection {
    Up,
    Down,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Fitness {
    value: f32,
    last_update: DateTime<Utc>,
}

pub enum FitnessState {
    Scrawny,
    Balanced,
    Chonky,
}

struct FitnessChange(f32);

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct MainMenuIndex(pub usize);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum GameOver {
    Retired,
    Dead(DeathCause),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum DeathCause {
    Starvation,
    Sickness,
}

impl Game {
    pub fn run(
        &mut self,
        terminal: &mut DefaultTerminal,
        rx: mpsc::Receiver<Trigger>,
    ) -> io::Result<()> {
        self.refresh_can_load();
        while !self.exit {
            match self.state {
                GameState::Menu => {
                    match rx.recv() {
                        Ok(trigger) => {
                            if let Trigger::Input(key_event) = trigger {
                                self.handle_key_event(key_event)
                            }
                        }
                        Err(e) => {
                            error!("Receiver error: {}.", e);
                            break;
                        }
                    }
                    terminal.draw(|frame| self.draw(frame))?;
                }
                GameState::CatchingUp => {
                    self.load();
                    terminal.draw(|frame| self.draw(frame))?;
                    self.catchup();
                    self.next_state(GameState::Running);
                }
                GameState::Running => {
                    match rx.recv() {
                        Ok(trigger) => match trigger {
                            Trigger::Input(key_event) => self.handle_key_event(key_event),
                            Trigger::Tick => {
                                if self.ratagotchi.is_over.is_none() {
                                    self.update_stats();
                                    self.ratagotchi.fitness_decay(Utc::now());
                                    self.tick_increase();
                                    self.back_to_main();
                                } else {
                                    self.set_view(GameView::GameOver);
                                    self.is_navigation_hidden = true;
                                }
                            }
                        },
                        Err(e) => {
                            error!("Receiver error: {}.", e);
                            break;
                        }
                    }
                    if self.ratagotchi.is_over.is_none()
                        && self.tick_progress.is_multiple_of(GAME_AUTOSAVE_FREQUENCY)
                    {
                        self.save();
                    }
                    terminal.draw(|frame| self.draw(frame))?;
                }
                GameState::Exiting => {
                    terminal.draw(|frame| self.draw(frame))?;
                    self.save();
                    thread::sleep(Duration::from_millis(1000));
                    self.exit();
                }
                GameState::HallOfFame => {
                    match rx.recv() {
                        Ok(trigger) => {
                            if let Trigger::Input(key_event) = trigger {
                                self.handle_key_event(key_event)
                            }
                        }
                        Err(e) => {
                            error!("Receiver error: {}.", e);
                            break;
                        }
                    }
                    terminal.draw(|frame| self.draw(frame))?;
                }
            }
        }
        info!("Stopping terminal interface.");
        Ok(())
    }

    fn draw(&self, frame: &mut Frame) {
        frame.render_widget(self, frame.area());
    }

    fn handle_key_event(&mut self, key_event: KeyEvent) {
        match self.state {
            GameState::Menu => self.handle_key_event_menu(key_event),
            GameState::Running => {
                if self.ratagotchi.is_over.is_some() {
                    self.handle_key_event_game_over(key_event)
                } else if self.activity_ticks > 0 || self.is_mini_game_running {
                    self.handle_key_event_busy(key_event)
                } else {
                    self.handle_key_event_running(key_event)
                }
            }
            GameState::HallOfFame => self.handle_key_event_hof(key_event),
            GameState::CatchingUp | GameState::Exiting => {}
        }
    }

    fn handle_key_event_menu(&mut self, key_event: KeyEvent) {
        match key_event.code {
            KeyCode::Up => self.main_menu_index_decrease(),
            KeyCode::Down => self.main_menu_index_increase(),
            KeyCode::Enter => self.main_menu_action(),
            KeyCode::Char('q') => self.exit = true,
            KeyCode::Esc => self.main_menu_popup = false,
            _ => {}
        }
    }

    fn handle_key_event_hof(&mut self, key_event: KeyEvent) {
        match key_event.code {
            KeyCode::Up => self.hall_of_fame_index = self.hall_of_fame_index.saturating_sub(1),
            KeyCode::Down => {
                let len = self.hall_of_fame.as_ref().map_or(0, Vec::len);
                self.hall_of_fame_index = (self.hall_of_fame_index + 1).min(len.saturating_sub(1));
            }
            KeyCode::Esc => {
                self.state = GameState::Menu;
                self.refresh_can_load();
            }
            KeyCode::Char('q') => self.exit = true,
            _ => {}
        }
    }

    fn handle_key_event_game_over(&mut self, key_event: KeyEvent) {
        match key_event.code {
            KeyCode::Char('q') => self.next_state(GameState::Exiting),
            KeyCode::Esc => {
                self.state = GameState::Menu;
                self.refresh_can_load();
            }
            _ => {}
        }
    }

    fn handle_key_event_busy(&mut self, key_event: KeyEvent) {
        match key_event.code {
            KeyCode::Char('q') => self.next_state(GameState::Exiting),
            KeyCode::Left | KeyCode::Right if self.is_mini_game_running => {
                self.change_minigame_pick()
            }
            _ => {}
        }
    }

    fn handle_key_event_running(&mut self, key_event: KeyEvent) {
        match key_event.code {
            KeyCode::Char('q') => self.next_state(GameState::Exiting),
            KeyCode::Right | KeyCode::Tab => self.next_view(),
            KeyCode::Left | KeyCode::BackTab => self.prev_view(),
            KeyCode::Enter => {
                if self.ratagotchi.is_asleep && self.highlighted_tab.is_action() {
                    // Block actions while ratagotchi sleeps
                } else {
                    if self.jump_to_action() {
                        self.is_navigation_hidden = true;
                        self.do_action();
                    } else if self.highlighted_tab == GameView::Lights {
                        self.ratagotchi.is_dark = !self.ratagotchi.is_dark;
                    } else if self.active_view != self.highlighted_tab {
                        self.change_view();
                    } else if self.highlighted_tab != GameView::Main {
                        self.is_navigation_hidden = true;
                        self.do_action();
                    }
                }
            }
            KeyCode::Esc => {
                self.set_view(GameView::Main);
                self.highlighted_tab = GameView::Main;
            }
            KeyCode::Up => self.change_choice(ChoiceDirection::Up),
            KeyCode::Down => self.change_choice(ChoiceDirection::Down),
            _ => {}
        }
    }

    fn next_view(&mut self) {
        self.highlighted_tab = match self.highlighted_tab {
            GameView::Main => GameView::Feed,
            GameView::Feed => GameView::Lights,
            GameView::Lights => GameView::Play,
            GameView::Play => GameView::Medicine,
            GameView::Medicine => GameView::Bath,
            GameView::Bath => GameView::Health,
            GameView::Health => GameView::Scold,
            GameView::Scold => GameView::Attention,
            GameView::Attention => GameView::Feed,
            _ => GameView::Main,
        };
    }

    fn prev_view(&mut self) {
        self.highlighted_tab = match self.highlighted_tab {
            GameView::Main => GameView::Attention,
            GameView::Feed => GameView::Attention,
            GameView::Lights => GameView::Feed,
            GameView::Play => GameView::Lights,
            GameView::Medicine => GameView::Play,
            GameView::Bath => GameView::Medicine,
            GameView::Health => GameView::Bath,
            GameView::Scold => GameView::Health,
            GameView::Attention => GameView::Scold,
            _ => GameView::Main,
        };
    }

    fn change_view(&mut self) {
        self.active_view = self.highlighted_tab.clone();
    }

    fn set_view(&mut self, view: GameView) {
        self.active_view = view;
    }

    fn tick_increase(&mut self) {
        let previous_activity_tick = self.activity_ticks;
        self.tick_progress += 1;
        self.activity_ticks = if self.activity_ticks > 0 {
            self.activity_ticks - 1
        } else {
            0
        };
        if previous_activity_tick == 1 {
            self.is_action_over = true;
        }
        if self.is_mini_game_running
            && let Some(result) = self.mini_game.run()
        {
            self.ratagotchi.change_stats(
                RatagotchiStats::Happiness,
                result * self.ratagotchi.bonus_coefficient(),
            );
            self.ratagotchi
                .change_stats(RatagotchiStats::Energy, -RATAGOTCHI_ENERGY_COST_PLAY);
            self.is_mini_game_running = false;
            self.is_navigation_hidden = false;
            self.set_view(GameView::Main);
        }
    }

    fn jump_to_action(&self) -> bool {
        if matches!(
            self.highlighted_tab,
            GameView::Bath | GameView::Medicine | GameView::Scold | GameView::Play
        ) {
            return true;
        }
        false
    }

    pub fn tick_decay(&mut self, ticks: f32) {
        let decay_multiplier = if self.ratagotchi.is_asleep {
            // Slower metabolism while asleep
            RATAGOTCHI_SLEEP_DECAY_MULTIPLIER
        } else {
            1.0
        };
        // Don't fall asleep while playing
        let can_fall_asleep = !self.is_mini_game_running && self.activity_ticks == 0;
        self.ratagotchi.update_sleep(ticks, can_fall_asleep);
        self.ratagotchi.change_stats(
            RatagotchiStats::Hunger,
            -RATAGOTCHI_DECAY_FACTOR_HUNGER * decay_multiplier * ticks,
        );
        // Starvation affects health
        if self.ratagotchi.hunger <= RATAGOTCHI_STAT_MIN_VALUE {
            self.ratagotchi.change_stats(
                RatagotchiStats::Health,
                -RATAGOTCHI_STARVATION_HEALTH_DAMAGE * ticks,
            );
        }
        self.ratagotchi.change_stats(
            RatagotchiStats::Health,
            -RATAGOTCHI_DECAY_FACTOR_HEALTH * (1.0 + self.ratagotchi.poop / 100.0) * ticks,
        );
        self.ratagotchi.change_stats(
            RatagotchiStats::Happiness,
            -RATAGOTCHI_DECAY_FACTOR_HAPPINESS
                * (100. / self.ratagotchi.hunger).min(RATAGOTCHI_DECAY_NEGLECT_CAP)
                * ticks,
        );
        self.ratagotchi.change_stats(
            RatagotchiStats::Discipline,
            -RATAGOTCHI_DECAY_FACTOR_DISCIPLINE
                * (100. / self.ratagotchi.happiness).min(RATAGOTCHI_DECAY_NEGLECT_CAP)
                * ticks,
        );
        self.ratagotchi.change_stats(
            RatagotchiStats::Poop,
            RATAGOTCHI_DECAY_FACTOR_POOP * decay_multiplier * ticks,
        );
    }

    pub fn update_stats(&mut self) {
        self.tick_decay(1.0);
        self.set_age_at(Utc::now());
        self.check_game_over();
    }

    // Conversion (real to simulated):
    // * 8 hrs  -> 1 month
    // * 4 days -> 1 year
    pub fn convert_secs_to_game_days(real_secs: f32) -> f32 {
        let days_per_second = 90.0 / SECONDS_PER_DAY;
        real_secs * days_per_second
    }

    pub fn convert_game_days_to_secs(game_days: f32) -> f32 {
        game_days * SECONDS_PER_DAY / 90.0
    }

    fn next_state(&mut self, state: GameState) {
        self.state = state;
    }

    fn change_choice(&mut self, direction: ChoiceDirection) {
        if self.active_view == GameView::Health {
            if direction == ChoiceDirection::Up {
                self.stats_screen = match self.stats_screen {
                    RenderStats::Stats => RenderStats::Happiness,
                    RenderStats::Discipline => RenderStats::Stats,
                    RenderStats::Hungry => RenderStats::Discipline,
                    RenderStats::Happiness => RenderStats::Hungry,
                };
            } else {
                self.stats_screen = match self.stats_screen {
                    RenderStats::Stats => RenderStats::Discipline,
                    RenderStats::Discipline => RenderStats::Hungry,
                    RenderStats::Hungry => RenderStats::Happiness,
                    RenderStats::Happiness => RenderStats::Stats,
                };
            }
        } else {
            self.choice = if self.choice == Choice::Top {
                Choice::Bottom
            } else {
                Choice::Top
            };
        }
    }

    fn back_to_main(&mut self) {
        if self.is_action_over && self.activity_ticks == 0 {
            self.active_view = GameView::default();
            self.highlighted_tab = GameView::default();
            self.is_action_over = false;
            self.is_navigation_hidden = false;
            self.is_refusing = false;
        }
    }

    fn do_action(&mut self) {
        let bonus = self.ratagotchi.bonus_coefficient();
        if self.highlighted_tab == GameView::Feed && self.active_view == GameView::Feed {
            let max_refusal_chance = match self.choice {
                Choice::Top => RATAGOTCHI_REFUSAL_MAX_CHEESE,
                Choice::Bottom => RATAGOTCHI_REFUSAL_MAX_RATFOOD,
            };
            if self.refusal_roll(max_refusal_chance, self.ratagotchi.hunger) {
                return;
            }
            let (hunger_restored, happiness_restored, fitness_variation) = match self.choice {
                Choice::Top => {
                    let fitness_variation =
                        if self.ratagotchi.hunger > RATAGOTCHI_STAT_SATED_THRESHOLD {
                            FitnessChange(RATAGOTCHI_FITNESS_CHANGE_L)
                        } else {
                            FitnessChange(RATAGOTCHI_FITNESS_CHANGE_S)
                        };
                    (STAT_INCREASE_FOOD_CHEESE, 10.0 * bonus, fitness_variation)
                }
                Choice::Bottom => {
                    let fitness_variation =
                        if self.ratagotchi.hunger > RATAGOTCHI_STAT_SATED_THRESHOLD {
                            FitnessChange(RATAGOTCHI_FITNESS_CHANGE_S)
                        } else {
                            FitnessChange(0.0)
                        };
                    (STAT_INCREASE_FOOD_RATFOOD, 5.0 * bonus, fitness_variation)
                }
            };
            self.reset_activity_ticks();
            self.ratagotchi
                .change_stats(RatagotchiStats::Hunger, hunger_restored);
            if self.ratagotchi.hunger >= RATAGOTCHI_STAT_MAX_VALUE {
                self.ratagotchi
                    .change_stats(RatagotchiStats::Energy, -RATAGOTCHI_ENERGY_COST_OVEREAT);
            }
            self.ratagotchi
                .change_stats(RatagotchiStats::Happiness, happiness_restored);
            self.ratagotchi.update_fitness(fitness_variation, 1);
        } else if self.highlighted_tab == GameView::Bath && self.active_view != GameView::Bath {
            self.active_view = GameView::Bath;
            self.reset_activity_ticks();
            let happiness_restored = if self.ratagotchi.poop > 50.0 {
                25.0 * bonus
            } else if self.ratagotchi.poop > 10.0 {
                15.0 * bonus
            } else {
                0.0
            };
            self.ratagotchi.poop = RATAGOTCHI_STAT_MIN_VALUE;
            self.ratagotchi
                .change_stats(RatagotchiStats::Happiness, happiness_restored);
        } else if self.highlighted_tab == GameView::Medicine
            && self.active_view != GameView::Medicine
        {
            self.active_view = GameView::Medicine;
            if self.refusal_roll(RATAGOTCHI_REFUSAL_MAX_MEDICINE, self.ratagotchi.health) {
                return;
            }
            self.reset_activity_ticks();
            self.ratagotchi.change_stats(RatagotchiStats::Health, 60.0);
            self.ratagotchi.is_asleep = false;
        } else if self.highlighted_tab == GameView::Scold && self.active_view != GameView::Scold {
            self.active_view = GameView::Scold;
            self.reset_activity_ticks();
            let happiness_hit = match self.ratagotchi.discipline > RATAGOTCHI_STAT_SATED_THRESHOLD {
                true => -20.0,
                false => -5.0,
            };
            self.ratagotchi
                .change_stats(RatagotchiStats::Discipline, 40.0);
            self.ratagotchi
                .change_stats(RatagotchiStats::Happiness, happiness_hit);
        } else if self.highlighted_tab == GameView::Play
            && self.active_view != GameView::Play
            && !self.is_mini_game_running
        {
            self.mini_game = MiniGame::new();
            self.active_view = GameView::Play;
            self.is_mini_game_running = true;
        }
    }

    fn change_minigame_pick(&mut self) {
        if self.mini_game.second_number == 0 {
            self.mini_game.current_pick = if self.mini_game.current_pick == MiniGamePick::Higher {
                MiniGamePick::Lower
            } else {
                MiniGamePick::Higher
            };
        }
    }

    fn exit(&mut self) {
        self.exit = true;
    }

    fn save(&mut self) {
        match get_storage_folder() {
            Ok(f) => {
                self.ratagotchi.last_update = Utc::now();
                let full_path = f.join("savegame.json");
                match serde_json::to_vec(&self.ratagotchi) {
                    Ok(data) => {
                        let _ = std::fs::write(full_path, data).inspect_err(|e| {
                            error!("Error while writing save file: {}.", e);
                        });
                    }
                    Err(e) => error!("Error while serialising save file: {}.", e),
                };
            }
            Err(e) => {
                error!("Error while getting storage folder: {}.", e);
            }
        }
    }

    fn read_save(&self) -> Option<Ratagotchi> {
        match get_storage_folder() {
            Ok(f) => {
                let json_data = std::fs::read(f.join("savegame.json")).ok()?;
                match serde_json::from_slice::<Ratagotchi>(&json_data) {
                    Ok(r) => Some(r),
                    Err(e) => {
                        error!("Error while reading save file: {}.", e);
                        None
                    }
                }
            }
            Err(e) => {
                error!("Error while getting storage folder: {}.", e);
                None
            }
        }
    }

    fn load(&mut self) {
        if let Some(r) = self.read_save() {
            self.ratagotchi = r;
        }
    }

    fn refresh_can_load(&mut self) {
        self.can_load = self.read_save().is_some_and(|r| r.is_over.is_none());
        if !self.can_load {
            self.main_menu_index = MainMenuIndex(1);
        }
    }

    fn catchup(&mut self) {
        let retirement = self.ratagotchi.birth
            + ChronoDuration::seconds(
                Self::convert_game_days_to_secs(RATAGOTCHI_RETIREMENT_AGE) as i64
            );
        let catchup_end = Utc::now().min(retirement);
        let time_delta = (catchup_end - self.ratagotchi.last_update).as_seconds_f32();
        let mut remaining_ticks = time_delta * 2.0;
        let mut elapsed_ticks = 0.0;
        while remaining_ticks > 0.0 {
            let chunk = remaining_ticks.min(GAME_CATCHUP_CHUNK_TICKS);
            self.tick_decay(chunk);
            remaining_ticks -= chunk;
            elapsed_ticks += chunk;
            if self.is_over().is_some() {
                break;
            }
        }
        let end = self.ratagotchi.last_update
            + ChronoDuration::milliseconds((elapsed_ticks * 500.0) as i64);
        self.ratagotchi.fitness_decay(end);
        self.set_age_at(end);
        self.check_game_over();
        info!(
            "Caught up {} ({} ticks).",
            human_friendly_time_delta((elapsed_ticks / 2.0) as i64),
            elapsed_ticks
        );
    }

    fn main_menu_index_increase(&mut self) {
        if !self.main_menu_popup {
            let current_index = self.main_menu_index.0;
            let new_index = (current_index + 1).min(3);
            self.main_menu_index = MainMenuIndex(new_index);
        }
    }

    fn main_menu_index_decrease(&mut self) {
        if !self.main_menu_popup {
            let current_index = self.main_menu_index.0;
            if current_index == 0 {
                return;
            }
            let new_index = current_index - 1;
            self.main_menu_index = MainMenuIndex(new_index);
        }
    }

    fn main_menu_action(&mut self) {
        match self.main_menu_index.0 {
            0 => {
                if self.can_load {
                    *self = Game {
                        state: GameState::CatchingUp,
                        ..Default::default()
                    };
                }
            }
            1 => {
                if self.main_menu_popup || !self.can_load {
                    info!("Starting a new game, save file discarded!");
                    *self = Game {
                        state: GameState::Running,
                        ..Default::default()
                    };
                } else {
                    self.main_menu_popup = true
                }
            }
            2 => {
                let hof_data = self.read_hall_of_fame();
                if hof_data.is_some() {
                    self.hall_of_fame = hof_data;
                    self.hall_of_fame_index = 0;
                    self.next_state(GameState::HallOfFame)
                }
            }
            3 => self.exit = true,
            _ => {}
        }
    }

    fn reset_activity_ticks(&mut self) {
        self.activity_ticks = RATAGOTCHI_ACTIVITY_DURATION;
    }

    fn refusal_roll(&mut self, max_refusal_chance: f32, need: f32) -> bool {
        if rand::random_range(0.0..1.0) >= self.ratagotchi.refusal_chance(max_refusal_chance, need)
        {
            return false;
        }
        self.is_refusing = true;
        self.reset_activity_ticks();
        self.ratagotchi.change_stats(
            RatagotchiStats::Discipline,
            -RATAGOTCHI_REFUSAL_DISCIPLINE_COST,
        );
        true
    }

    fn is_over(&self) -> Option<GameOver> {
        if self.ratagotchi.health <= RATAGOTCHI_STAT_MIN_VALUE {
            let cause = if self.ratagotchi.hunger <= RATAGOTCHI_STAT_MIN_VALUE {
                DeathCause::Starvation
            } else {
                DeathCause::Sickness
            };
            Some(GameOver::Dead(cause))
        } else if self.ratagotchi.age >= RATAGOTCHI_RETIREMENT_AGE {
            Some(GameOver::Retired)
        } else {
            None
        }
    }

    fn read_hall_of_fame(&self) -> Option<Vec<Ratagotchi>> {
        match get_storage_folder() {
            Ok(f) => {
                let full_path = f.join("hall_of_fame.json");
                if let Ok(json_data) = std::fs::read(full_path) {
                    match serde_json::from_slice::<Vec<Ratagotchi>>(&json_data) {
                        Ok(r) => Some(r),
                        Err(e) => {
                            error!("Error while reading hall of fame file: {}.", e);
                            None
                        }
                    }
                } else {
                    None
                }
            }
            Err(e) => {
                error!("Error while getting storage folder: {}.", e);
                None
            }
        }
    }

    fn save_hall_of_fame(&self) {
        let mut hall_of_fame_data = self.read_hall_of_fame().unwrap_or_default();

        // Check for duplicates
        let duplicate = hall_of_fame_data
            .iter()
            .any(|item| item.birth == self.ratagotchi.birth);

        if !duplicate {
            match get_storage_folder() {
                Ok(f) => {
                    let full_path = f.join("hall_of_fame.json");
                    hall_of_fame_data.push(self.ratagotchi.clone());
                    match serde_json::to_vec(&hall_of_fame_data) {
                        Ok(data) => {
                            let _ = std::fs::write(full_path, data).inspect_err(|e| {
                                error!("Error while writing hall of fame file: {}.", e);
                            });
                        }
                        Err(e) => error!("Error while serialising hall of fame file: {}.", e),
                    };
                }
                Err(e) => {
                    error!("Error while getting storage folder: {}.", e);
                }
            }
        }
    }

    fn set_age_at(&mut self, at: DateTime<Utc>) {
        let real_secs_delta = (at - self.ratagotchi.birth).as_seconds_f32();
        self.ratagotchi.age =
            Self::convert_secs_to_game_days(real_secs_delta).min(RATAGOTCHI_RETIREMENT_AGE);
        self.ratagotchi.update_weight();
    }

    fn check_game_over(&mut self) {
        if let Some(over) = self.is_over() {
            self.ratagotchi.is_over = Some(over);
            self.set_view(GameView::GameOver);
            self.is_navigation_hidden = true;
            self.save_hall_of_fame();
            self.save();
        }
    }
}

pub enum Trigger {
    Input(KeyEvent),
    Tick,
}

pub fn handle_input_events(tx: mpsc::Sender<Trigger>) {
    loop {
        match crossterm::event::read() {
            Ok(Event::Key(key_event)) => {
                if let Err(e) = tx.send(Trigger::Input(key_event)) {
                    error!("Failed to transmit key event: {}.", e);
                    break;
                }
            }
            Ok(_) => {} // Discard all the other event types
            Err(e) => {
                error!("Failed to read terminal event: {}.", e);
            }
        }
    }
}

pub fn tick_lapse(tx: mpsc::Sender<Trigger>) {
    loop {
        thread::sleep(Duration::from_millis(500));
        if let Err(e) = tx.send(Trigger::Tick) {
            error!("Failed to transmit tick: {}.", e);
            break;
        }
    }
}

impl Default for Ratagotchi {
    fn default() -> Self {
        let birth_weight = Self::starting_weight();
        Ratagotchi {
            hunger: RATAGOTCHI_STAT_MAX_VALUE,
            health: RATAGOTCHI_STAT_MAX_VALUE,
            happiness: RATAGOTCHI_STAT_MAX_VALUE,
            discipline: RATAGOTCHI_STAT_MAX_VALUE,
            birth_weight,
            weight: birth_weight,
            fitness: Fitness {
                value: 1.0,
                last_update: Utc::now(),
            },
            poop: RATAGOTCHI_STAT_MIN_VALUE,
            birth: Utc::now(),
            age: RATAGOTCHI_STAT_MIN_VALUE,
            last_update: Utc::now(),
            energy: RATAGOTCHI_STAT_MAX_VALUE,
            is_asleep: false,
            is_dark: false,
            is_over: None,
        }
    }
}

impl Ratagotchi {
    pub fn new() -> Self {
        Default::default()
    }

    pub fn print_age(&self) -> String {
        if self.age < 1.0 {
            "newborn".to_string()
        } else if self.age < 30.0 {
            format!(
                "{} day{}",
                self.age.floor(),
                if self.age >= 2.0 { "s" } else { "" }
            )
        } else if self.age < 365.0 {
            format!(
                "{} mo{}",
                (self.age / 30.0).floor(),
                if self.age / 30.0 >= 2.0 { "s" } else { "" }
            )
        } else {
            format!(
                "{} yr{}",
                (self.age / 365.0).floor(),
                if self.age / 365.0 >= 2.0 { "s" } else { "" }
            )
        }
    }

    pub fn print_weight(&self) -> String {
        if self.weight < 10.0 {
            format!("{:.1} g", self.weight)
        } else {
            format!("{} g", self.weight.round())
        }
    }

    pub fn print_fitness(&self) -> String {
        let fitness = match self.fitness_state() {
            FitnessState::Scrawny => "(scrawny)",
            FitnessState::Balanced => "",
            FitnessState::Chonky => "(chonky)",
        };
        fitness.to_string()
    }

    fn fitness_state(&self) -> FitnessState {
        if self.fitness.value < 0.75 {
            FitnessState::Scrawny
        } else if self.fitness.value > 1.25 {
            FitnessState::Chonky
        } else {
            FitnessState::Balanced
        }
    }

    pub fn fitness_suffix(&self) -> String {
        let fitness = match self.fitness_state() {
            FitnessState::Scrawny => "-scrawny",
            FitnessState::Balanced => "",
            FitnessState::Chonky => "-chonky",
        };
        fitness.to_string()
    }

    fn starting_weight() -> f32 {
        rand::random_range(RATAGOTCHI_BIRTH_WEIGHT_RANGE.0..=RATAGOTCHI_BIRTH_WEIGHT_RANGE.1)
    }

    // Key Milestone Weights
    // * Birth: 5 to 8 grams (saved in birth_weight) up to 50g
    // * Juvenile (1 to 8 months): from 50g to 200g
    // * Adult (8 months onwards): up to 450g
    fn update_weight(&mut self) {
        let milestone_months = (1.0, 8.0);
        let milestone_weights = (50.0, 200.0, 450.0);
        let months = self.age / 30.0;
        let weight = if months <= milestone_months.0 {
            self.birth_weight + months * (milestone_weights.0 - self.birth_weight)
        } else if months <= milestone_months.1 {
            let net_months = months - milestone_months.0;
            milestone_weights.0
                + net_months * (milestone_weights.1 - milestone_weights.0)
                    / (milestone_months.1 - milestone_months.0)
        } else {
            let net_months = months - milestone_months.1;
            let exp_growth_rate = 0.5;
            let remaining_growth = milestone_weights.2 - milestone_weights.1;
            milestone_weights.2 - remaining_growth * (-exp_growth_rate * net_months).exp()
        };

        self.weight = weight * self.fitness.value;
    }

    fn update_fitness(&mut self, variation: FitnessChange, multiplier: usize) {
        self.fitness.value = (self.fitness.value + variation.0 * multiplier as f32).clamp(0.5, 1.5);
    }

    fn fitness_decay(&mut self, until: DateTime<Utc>) {
        let last_update = self.fitness.last_update;
        let time_delta = (until - last_update).as_seconds_f32();
        let num_fitness_decays = (time_delta / RATAGOTCHI_FITNESS_DECAY_INTERVAL).floor() as usize;
        if num_fitness_decays > 0 {
            self.update_fitness(
                FitnessChange(-RATAGOTCHI_FITNESS_CHANGE_S),
                num_fitness_decays,
            );
            self.fitness.last_update = last_update
                + ChronoDuration::seconds(
                    (RATAGOTCHI_FITNESS_DECAY_INTERVAL as usize * num_fitness_decays) as i64,
                );
        }
    }

    fn change_stats(&mut self, which_stat: RatagotchiStats, variation: f32) {
        match which_stat {
            RatagotchiStats::Hunger => {
                self.hunger = (self.hunger + variation)
                    .clamp(RATAGOTCHI_STAT_MIN_VALUE, RATAGOTCHI_STAT_MAX_VALUE);
            }
            RatagotchiStats::Health => {
                self.health = (self.health + variation)
                    .clamp(RATAGOTCHI_STAT_MIN_VALUE, RATAGOTCHI_STAT_MAX_VALUE);
            }
            RatagotchiStats::Happiness => {
                self.happiness = (self.happiness + variation)
                    .clamp(RATAGOTCHI_STAT_MIN_VALUE, RATAGOTCHI_STAT_MAX_VALUE);
            }
            RatagotchiStats::Discipline => {
                self.discipline = (self.discipline + variation)
                    .clamp(RATAGOTCHI_STAT_MIN_VALUE, RATAGOTCHI_STAT_MAX_VALUE);
            }
            RatagotchiStats::Poop => {
                self.poop = (self.poop + variation)
                    .clamp(RATAGOTCHI_STAT_MIN_VALUE, RATAGOTCHI_STAT_MAX_VALUE);
            }
            RatagotchiStats::Energy => {
                self.energy = (self.energy + variation)
                    .clamp(RATAGOTCHI_STAT_MIN_VALUE, RATAGOTCHI_STAT_MAX_VALUE);
            }
        };
    }

    fn refusal_chance(&self, max_refusal_chance: f32, need: f32) -> f32 {
        if self.discipline >= RATAGOTCHI_REFUSAL_THRESHOLD {
            0.0
        } else {
            let weight =
                (RATAGOTCHI_REFUSAL_THRESHOLD - self.discipline) / RATAGOTCHI_REFUSAL_THRESHOLD;
            max_refusal_chance * weight * weight * (need / 100.0)
        }
    }

    fn update_sleep(&mut self, ticks: f32, can_fall_asleep: bool) {
        if self.is_asleep {
            let recover = if self.is_dark {
                RATAGOTCHI_RECOVERY_FACTOR_ENERGY
            } else {
                self.change_stats(
                    RatagotchiStats::Happiness,
                    -RATAGOTCHI_DECAY_FACTOR_HAPPINESS * ticks,
                );
                RATAGOTCHI_RECOVERY_FACTOR_ENERGY / 2.0
            };
            self.change_stats(RatagotchiStats::Energy, recover * ticks);
            if self.energy >= RATAGOTCHI_STAT_MAX_VALUE
                || (!self.is_dark && self.energy >= RATAGOTCHI_STAT_SATED_THRESHOLD)
            {
                self.is_asleep = false;
            }
        } else {
            self.change_stats(
                RatagotchiStats::Energy,
                -RATAGOTCHI_DECAY_FACTOR_ENERGY * ticks,
            );
            if can_fall_asleep
                && (self.energy <= RATAGOTCHI_ENERGY_EXHAUSTED_THRESHOLD
                    || (self.is_dark && self.energy <= RATAGOTCHI_ENERGY_DROWSY_THRESHOLD))
            {
                self.is_asleep = true;
            }
        }
    }

    fn bonus_coefficient(&self) -> f32 {
        let health_factor = (self.health / RATAGOTCHI_BONUS_HEALTH_THRESHOLD).min(1.0);
        RATAGOTCHI_BONUS_MIN + (1.0 - RATAGOTCHI_BONUS_MIN) * health_factor
    }
}
