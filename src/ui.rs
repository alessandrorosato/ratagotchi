use std::{fmt, fs::File, io::BufReader, path::Path};

use chrono::{SubsecRound, Utc};
use image::{AnimationDecoder, ImageReader, RgbaImage, codecs::gif::GifDecoder};
use ratatui::{
    buffer::Buffer,
    layout::{Alignment, Constraint, Flex, Layout, Rect},
    style::{Color, Style, Stylize},
    symbols::border,
    text::{Line, Span},
    widgets::{Block, Clear, List, ListState, Padding, Paragraph, StatefulWidget, Widget},
};
use tui_big_text::{BigText, PixelSize};

use crate::{
    config::{
        RATAGOTCHI_ACTIVITY_DURATION, RATAGOTCHI_BONUS_HEALTH_THRESHOLD,
        RATAGOTCHI_ENERGY_DROWSY_THRESHOLD,
    },
    game::{Choice, DeathCause, Game, GameOver, GameState, Ratagotchi},
    minigame::MiniGamePick,
    utils::human_friendly_time_delta,
    widgets::ProgressBar,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum GameView {
    #[default]
    Main,
    Feed,
    Lights,
    Play,
    Medicine,
    Bath,
    Health,
    Scold,
    Attention,
    GameOver,
}

impl GameView {
    pub fn is_action(&self) -> bool {
        matches!(
            self,
            GameView::Feed | GameView::Play | GameView::Bath | GameView::Scold
        )
    }
}

#[derive(Debug, Default)]
pub enum RenderStats {
    #[default]
    Stats,
    Discipline,
    Hungry,
    Happiness,
}

#[derive(Debug)]
enum VerticalPosition {
    Center,
    Bottom,
}

impl VerticalPosition {
    fn as_padding(&self, area_height: u16, img_line_count: usize) -> Padding {
        let area_height_adjusted = if area_height > 2 {
            area_height - 2
        } else {
            area_height
        } as usize;
        match self {
            VerticalPosition::Center => {
                let top_padding = if area_height_adjusted > img_line_count {
                    (area_height_adjusted - img_line_count) / 2
                } else {
                    0
                };
                Padding::top(top_padding as u16)
            }
            VerticalPosition::Bottom => {
                let top_padding = area_height_adjusted.saturating_sub(img_line_count);
                Padding::top(top_padding as u16)
            }
        }
    }
}

impl fmt::Display for GameView {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:?}", self)
    }
}

impl GameView {
    fn index(&self) -> usize {
        match self {
            GameView::Main | GameView::GameOver => 0,
            GameView::Feed => 1,
            GameView::Lights => 2,
            GameView::Play => 3,
            GameView::Medicine => 4,
            GameView::Bath => 5,
            GameView::Health => 6,
            GameView::Scold => 7,
            GameView::Attention => 8,
        }
    }
}

fn navigation_row(game: &Game, area: Rect, buf: &mut Buffer, is_top: bool) {
    if game.is_navigation_hidden {
        return;
    }
    let (titles, selected) = if is_top {
        let tab_titles = vec![
            GameView::Feed.to_string(),
            GameView::Lights.to_string(),
            GameView::Play.to_string(),
            GameView::Medicine.to_string(),
        ];
        let selected_tab = if game.highlighted_tab.index() > 0 {
            Some(game.highlighted_tab.index())
        } else {
            None
        };
        (tab_titles, selected_tab)
    } else {
        let tab_titles = vec![
            GameView::Bath.to_string(),
            GameView::Health.to_string(),
            GameView::Scold.to_string(),
            GameView::Attention.to_string(),
        ];
        let selected_tab = if game.highlighted_tab.index() >= 5 {
            Some(game.highlighted_tab.index() - 4)
        } else {
            None
        };
        (tab_titles, selected_tab)
    };

    let tab_constraints = vec![
        Constraint::Fill(2),
        Constraint::Length(16),
        Constraint::Fill(1),
        Constraint::Length(16),
        Constraint::Fill(1),
        Constraint::Length(16),
        Constraint::Fill(1),
        Constraint::Length(16),
        Constraint::Fill(2),
    ];

    let tab_chunks = Layout::horizontal(tab_constraints)
        .flex(Flex::SpaceEvenly)
        .split(area);
    for (i, title) in titles.iter().enumerate() {
        let index_to_tab = 2 * i + 1;
        let is_selected = i + 1 == selected.unwrap_or_default();
        let block = Block::new()
            .bg(if is_selected {
                Color::White
            } else {
                Color::default()
            })
            .fg(if is_selected {
                Color::Black
            } else {
                Color::default()
            });
        self::render_image_as_paragraph(
            format!("assets/navigation/{}.png", title),
            tab_chunks[index_to_tab],
            VerticalPosition::Center,
            None,
        )
        .style(if is_selected {
            Style::default().fg(Color::Black)
        } else {
            Style::default().fg(Color::White)
        })
        .block(block)
        .render(tab_chunks[index_to_tab], buf);
    }
}

impl Widget for &Game {
    fn render(self, area: Rect, buf: &mut Buffer) {
        match self.state {
            GameState::Menu => render_main_menu(self, area, buf),
            GameState::CatchingUp => render_catching_up(self, area, buf),
            GameState::Running => render_view(self, area, buf),
            GameState::Exiting => render_exiting(area, buf),
            GameState::HallOfFame => render_hall_of_fame(self, area, buf),
        }
    }
}

fn render_main_menu(game: &Game, area: Rect, buf: &mut Buffer) {
    let title = Line::from(" Ratagotchi - Main Menu ".bold());
    let vertical_layout = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(20),
        Constraint::Fill(1),
    ])
    .spacing(1)
    .split(area);
    let horizontal_layout =
        Layout::horizontal([Constraint::Fill(1), Constraint::Min(5), Constraint::Fill(1)])
            .spacing(1)
            .split(vertical_layout[1]);

    let vertical_layout = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(3),
        Constraint::Length(3),
        Constraint::Length(3),
        Constraint::Length(3),
        Constraint::Fill(1),
    ])
    .spacing(1)
    .split(horizontal_layout[1]);

    Block::bordered()
        .title(title.centered())
        .title_bottom(get_menu_instructions())
        .border_set(border::THICK)
        .render(horizontal_layout[1], buf);

    let labels = ["Load Ratagotchi", "New Ratagotchi", "Hall of Fame", "Quit"];
    let widest_label = labels.iter().map(|l| l.len()).max().unwrap_or(10) + 6;

    for (i, title) in labels.iter().enumerate() {
        let is_disabled = i == 0 && !game.can_load;
        let is_selected = i == game.main_menu_index.0;
        let row_chunks = Layout::horizontal([
            Constraint::Fill(1),
            Constraint::Length(widest_label as u16),
            Constraint::Fill(1),
        ])
        .split(vertical_layout[i + 1]);

        let block = Block::new()
            .bg(if is_selected {
                Color::White
            } else {
                Color::default()
            })
            .fg(if is_selected {
                Color::Black
            } else {
                Color::default()
            });
        Paragraph::new(vec![Line::default(), Line::from(title.to_string())])
            .style(Style::default().fg(Color::White))
            .block(block)
            .centered()
            .style(if is_selected {
                Style::default().fg(Color::Black)
            } else if is_disabled {
                Style::default().fg(Color::DarkGray)
            } else {
                Style::default().fg(Color::White)
            })
            .render(row_chunks[1], buf);
    }

    if game.main_menu_popup {
        let popup_block = Block::bordered().title(Line::from(" Danger ").bold());
        let centered_area = area.centered(
            Constraint::Length(widest_label as u16 * 2),
            Constraint::Length(7),
        );
        Clear.render(centered_area, buf);
        let popup_content = vec![
            Line::default(),
            Line::from(" Previous progress will be lost!").bold(),
            Line::from(" * Press <Enter> again to proceed."),
            Line::from(" * Press <Esc> to dismiss this modal."),
        ];
        Paragraph::new(popup_content)
            .block(popup_block)
            .render(centered_area, buf);
    }
}

fn render_catching_up(game: &Game, area: Rect, buf: &mut Buffer) {
    let title = Line::from(" Ratagotchi ".bold());
    let vertical_layout = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(3),
        Constraint::Fill(1),
    ])
    .spacing(1)
    .split(area);
    let horizontal_layout =
        Layout::horizontal([Constraint::Fill(1), Constraint::Min(5), Constraint::Fill(1)])
            .spacing(1)
            .split(vertical_layout[1]);

    let block = Block::bordered()
        .title(title.centered())
        .border_set(border::THICK);

    let time_delta = (Utc::now() - game.ratagotchi.last_update).num_seconds();
    let human_speech = human_friendly_time_delta(time_delta);
    let line = Line::from(format!("Catching Up: {}", human_speech));

    Paragraph::new(line)
        .block(block)
        .style(Style::new().white())
        .centered()
        .render(horizontal_layout[1], buf);
}

fn render_exiting(area: Rect, buf: &mut Buffer) {
    let title = Line::from(" Ratagotchi ".bold());
    let vertical_layout = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(3),
        Constraint::Fill(1),
    ])
    .spacing(1)
    .split(area);
    let horizontal_layout =
        Layout::horizontal([Constraint::Fill(1), Constraint::Min(5), Constraint::Fill(1)])
            .spacing(1)
            .split(vertical_layout[1]);

    let block = Block::bordered()
        .title(title.centered())
        .border_set(border::THICK);

    let line = Line::from("Saving progress...");

    Paragraph::new(line)
        .block(block)
        .style(Style::new().white())
        .centered()
        .render(horizontal_layout[1], buf);
}

fn render_view(game: &Game, area: Rect, buf: &mut Buffer) {
    let title = Line::from(" Ratagotchi ".bold());
    let layout = Layout::vertical([
        Constraint::Length(5),
        Constraint::Fill(1),
        Constraint::Length(5),
    ])
    .spacing(1);

    let block = Block::bordered()
        .title(title.centered())
        .title_bottom(if game.ratagotchi.is_over.is_none() {
            get_instructions()
        } else {
            get_hof_instructions()
        })
        .border_set(border::THICK);

    let [top, main, bottom] = block.inner(area).layout(&layout);

    // Render outer border
    block.render(area, buf);

    navigation_row(game, top, buf, true);
    navigation_row(game, bottom, buf, false);

    match game.active_view {
        GameView::Main => render_main(game, main, buf),
        GameView::Feed => render_feed(game, main, buf),
        GameView::Lights => render_main(game, main, buf),
        GameView::Play => render_play(game, (main, bottom), buf),
        GameView::Medicine => render_medicine(game, main, buf),
        GameView::Bath => render_bath(game, main, buf),
        GameView::Health => render_health(game, main, buf),
        GameView::Scold => render_scold(game, main, buf),
        GameView::Attention => render_attention(game, main, buf),
        GameView::GameOver => {
            if let Some(game_over) = &game.ratagotchi.is_over {
                render_game_over(&game.ratagotchi, main, buf, game_over);
            }
        }
    }
}

fn render_image_as_paragraph(
    path: String,
    area: Rect,
    vertical_position: VerticalPosition,
    frame: Option<usize>,
) -> Paragraph<'static> {
    let rgba_img = match frame {
        Some(f) => {
            if let Ok(file) = File::open(&path) {
                let reader = BufReader::new(file);
                let decoder = GifDecoder::new(reader).unwrap();
                let mut frames = decoder.into_frames();
                if let Some(frame) = frames.nth(f) {
                    frame.unwrap().into_buffer()
                } else {
                    panic!("Error during frame selection: {}", path.to_lowercase());
                }
            } else {
                panic!("Can't open asset: {}", path.to_lowercase());
            }
        }
        None => {
            let image_reader = match ImageReader::open(path.to_lowercase()) {
                Ok(r) => r,
                Err(_) => panic!("Can't find asset: {}", path.to_lowercase()),
            };

            match image_reader.decode() {
                Ok(image) => image.into_rgba8(),
                Err(_) => panic!("Can't decode asset: {}", path.to_lowercase()),
            }
        }
    };

    let lines = img_to_lines(&rgba_img);

    let padding = vertical_position.as_padding(area.height, lines.len());

    let block = Block::new().padding(padding);

    Paragraph::new(lines)
        .block(block)
        .style(Style::new().white())
        .centered()
}

fn render_wave_over_image(
    image_path: String,
    wave_path: String,
    area: Rect,
    vertical_position: VerticalPosition,
    frame: Option<usize>,
    activity_tick: usize,
    buf: &mut Buffer,
) {
    let mut line_imgs = Vec::new();
    for path in [image_path, wave_path].iter() {
        let rgba_img = match frame {
            Some(f) if Path::new(&path).extension().and_then(|ext| ext.to_str()) == Some("gif") => {
                let file = File::open(path).unwrap();
                let reader = BufReader::new(file);
                let decoder = GifDecoder::new(reader).unwrap();
                let mut frames = decoder.into_frames();
                let frame = frames.nth(f);

                frame.unwrap().unwrap().into_buffer()
            }
            _ => {
                let image_reader = match ImageReader::open(path.to_lowercase()) {
                    Ok(r) => r,
                    Err(_) => panic!("Can't find asset: {}", path.to_lowercase()),
                };

                image_reader.decode().unwrap().into_rgba8()
            }
        };

        let lines = img_to_lines(&rgba_img);

        line_imgs.push(lines);
    }

    let max_line_len = line_imgs.iter().map(|l| l.len()).max().unwrap_or(0);
    let image_padding = vertical_position.as_padding(area.height, max_line_len);

    let wave_position_index = activity_tick.abs_diff(4);
    let wave_position_h =
        area.width / (RATAGOTCHI_ACTIVITY_DURATION - 4) as u16 * wave_position_index as u16;
    let wave_padding = if activity_tick > 4 {
        Padding {
            left: wave_position_h,
            top: image_padding.top,
            ..Default::default()
        }
    } else {
        Padding {
            right: wave_position_h,
            top: image_padding.top,
            ..Default::default()
        }
    };

    Paragraph::new(line_imgs[0].clone())
        .block(Block::new().padding(image_padding))
        .style(Style::new().white())
        .centered()
        .render(area, buf);
    Paragraph::new(line_imgs[1].clone())
        .block(Block::new().padding(wave_padding))
        .style(Style::new().white())
        .centered()
        .render(area, buf);
}

// Returns as white monochrome lines
pub fn img_to_lines<'a>(img: &RgbaImage) -> Vec<Line<'a>> {
    let width = img.width();
    let height = img.height();
    let mut lines = Vec::new();

    let transparent_fallback = image::Rgba([0u8, 0u8, 0u8, 0u8]);

    for y in (0..height).step_by(2) {
        let mut row_spans = Vec::new();

        for x in 0..width {
            let top_pixel = img.get_pixel(x, y);
            let bottom_pixel = if y + 1 < height {
                img.get_pixel(x, y + 1)
            } else {
                &transparent_fallback
            };

            // Check alpha channel: true if the pixel is "mostly" transparent
            let top_is_transparent = top_pixel[3] < 128;
            let bottom_is_transparent = bottom_pixel[3] < 128;

            let span = match (top_is_transparent, bottom_is_transparent) {
                (true, true) => Span::raw(" "),
                (true, false) => Span::styled("▄", Style::default()),
                (false, true) => Span::styled("▀", Style::default()),
                (false, false) => Span::styled("█", Style::default()),
            };
            row_spans.push(span);
        }

        lines.push(Line::from(row_spans));
    }

    lines
}

fn get_instructions() -> Line<'static> {
    Line::from(" <Left/Right> main navigation, <Up/Down> inner navigation, <Enter> select, <Esc> return to main view, <q> quit ".to_string())
    .alignment(Alignment::Center)
}

fn get_hof_instructions() -> Line<'static> {
    Line::from(" <Esc> return to main menu, <q> quit ".to_string()).alignment(Alignment::Center)
}

fn get_menu_instructions() -> Line<'static> {
    Line::from(" <Up/Down> change selection, <Enter> select, <q> quit ".to_string())
        .alignment(Alignment::Center)
}

fn two_by_two_layout(area: Rect) -> [Rect; 4] {
    let rows =
        Layout::vertical([Constraint::Percentage(50), Constraint::Percentage(50)]).spacing(1);
    let block = Block::new();
    let [top_row, bottom_row] = block.inner(area).layout(&rows);
    let choice_layout =
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]);
    let choice_row_top = Block::new();
    let [top_left, top_right] = choice_row_top.inner(top_row).layout(&choice_layout);
    let choice_row_bottom = Block::new();
    let [bottom_left, bottom_right] = choice_row_bottom.inner(bottom_row).layout(&choice_layout);
    [top_left, top_right, bottom_left, bottom_right]
}

fn center_and_columns_layout(area: Rect) -> [Rect; 3] {
    let rows = Layout::horizontal([
        Constraint::Min(30),
        Constraint::Fill(1),
        Constraint::Min(30),
    ])
    .spacing(1);
    let block = Block::new();
    let [left, main_area, right] = block.inner(area).layout(&rows);

    [left, main_area, right]
}

// Render the top half with the title and return the bottom one
fn render_stats_title(title: Line<'_>, area: Rect, buf: &mut Buffer) -> Rect {
    let rows =
        Layout::vertical([Constraint::Percentage(50), Constraint::Percentage(50)]).spacing(1);
    let block = Block::new();
    let [top_row, bottom_row] = block.inner(area).layout(&rows);

    let num_lines = 1;
    let text_height = num_lines * 8;
    let sub_rows = Layout::vertical([Constraint::Min(0), Constraint::Length(text_height as u16)])
        .split(top_row);

    BigText::builder()
        .pixel_size(PixelSize::Full)
        .style(Style::new().white())
        .centered()
        .lines([title])
        .build()
        .render(sub_rows[1], buf);
    bottom_row
}

fn render_stats_hearts(value: f32, area: Rect, buf: &mut Buffer) {
    let hearts_layout = Layout::horizontal([
        Constraint::Min(0),
        Constraint::Length(16),
        Constraint::Length(16),
        Constraint::Length(16),
        Constraint::Length(16),
        Constraint::Min(0),
    ])
    .spacing(4)
    .split(area);

    let full_hearts = (value / 25.0).ceil() as usize;

    for i in 1..hearts_layout.len() - 1 {
        let which_image = if full_hearts >= i {
            "assets/heart.png"
        } else {
            "assets/heart-empty.png"
        };
        self::render_image_as_paragraph(
            which_image.to_string(),
            area,
            VerticalPosition::Center,
            None,
        )
        .centered()
        .render(hearts_layout[i], buf);
    }
}

fn render_main(game: &Game, area: Rect, buf: &mut Buffer) {
    let [left, center, right] = center_and_columns_layout(area);
    let left_column_layout =
        Layout::vertical([Constraint::Length(8), Constraint::Fill(1)]).split(left);
    let right_column_layout =
        Layout::vertical([Constraint::Length(8), Constraint::Fill(1)]).split(right);

    // Badly sick, call an ambulance!
    if game.ratagotchi.health <= 20. {
        self::render_image_as_paragraph(
            "assets/ambulance.gif".to_string(),
            right_column_layout[0],
            VerticalPosition::Center,
            Some(game.tick_progress % 2),
        )
        .centered()
        .render(right_column_layout[0], buf);
    }

    if game.ratagotchi.is_dark {
        let asset_path = if game.ratagotchi.is_asleep {
            "assets/ratagotchi/sleep-dark.gif".to_string()
        } else {
            "assets/ratagotchi/idle-dark.gif".to_string()
        };
        self::render_image_as_paragraph(
            asset_path,
            center,
            VerticalPosition::Center,
            Some(game.tick_progress % 2),
        )
        .centered()
        .render(center, buf);
    } else {
        let (asset_path, frame) = if game.ratagotchi.is_asleep {
            (
                format!(
                    "assets/ratagotchi/sleep{}.gif",
                    game.ratagotchi.fitness_suffix()
                ),
                Some(game.tick_progress % 2),
            )
        } else
        // If sick, it coughs sometimes
        if game.ratagotchi.health <= RATAGOTCHI_BONUS_HEALTH_THRESHOLD
            && game.tick_progress.is_multiple_of(13)
        {
            (
                format!(
                    "assets/ratagotchi/cough{}.png",
                    game.ratagotchi.fitness_suffix()
                ),
                None,
            )
        } else
        // If drowsy, it dozes off sometimes
        if game.ratagotchi.energy <= RATAGOTCHI_ENERGY_DROWSY_THRESHOLD
            && game.tick_progress.is_multiple_of(7)
        {
            (
                format!(
                    "assets/ratagotchi/drowsy{}.png",
                    game.ratagotchi.fitness_suffix()
                ),
                None,
            )
        } else {
            (
                format!(
                    "assets/ratagotchi/idle{}.gif",
                    game.ratagotchi.fitness_suffix()
                ),
                Some(game.tick_progress % 2),
            )
        };

        self::render_image_as_paragraph(asset_path, center, VerticalPosition::Center, frame)
            .centered()
            .render(center, buf);

        // Define the poop situation
        if game.ratagotchi.poop >= 50. {
            self::render_image_as_paragraph(
                "assets/poop.gif".to_string(),
                left_column_layout[1],
                VerticalPosition::Bottom,
                Some(game.tick_progress % 2),
            )
            .centered()
            .render(left_column_layout[1], buf);
        }

        if game.ratagotchi.poop >= 95. {
            self::render_image_as_paragraph(
                "assets/poop.gif".to_string(),
                right_column_layout[1],
                VerticalPosition::Center,
                Some(game.tick_progress % 2),
            )
            .centered()
            .render(right_column_layout[1], buf);
        }
    }
}

fn render_feed(game: &Game, area: Rect, buf: &mut Buffer) {
    if game.activity_ticks > 0 {
        let view_layout =
            Layout::horizontal([Constraint::Min(16), Constraint::Fill(1)]).split(area);
        let left_column =
            Layout::vertical([Constraint::Min(16), Constraint::Fill(1)]).split(view_layout[0]);

        if game.is_refusing {
            self::render_image_as_paragraph(
                format!(
                    "assets/ratagotchi/refusal{}.gif",
                    game.ratagotchi.fitness_suffix()
                ),
                area,
                VerticalPosition::Center,
                Some(game.tick_progress % 2),
            )
            .centered()
            .render(area, buf);
        } else {
            // Use the feeding item to run a short animation
            self::render_image_as_paragraph(
                format!(
                    "assets/ratagotchi/eat{}.gif",
                    game.ratagotchi.fitness_suffix()
                ),
                view_layout[1],
                VerticalPosition::Center,
                Some(game.activity_ticks % 2),
            )
            .centered()
            .render(view_layout[1], buf);

            // Food being chopped away
            let food_asset = if game.choice == Choice::Top {
                "assets/cheese-eat.gif"
            } else {
                "assets/ratfood-eat.gif"
            };
            self::render_image_as_paragraph(
                food_asset.to_string(),
                left_column[0],
                VerticalPosition::Center,
                Some(4 - (game.activity_ticks / 2)),
            )
            .centered()
            .render(left_column[0], buf);
        }
    } else {
        let [top_left, top_right, bottom_left, bottom_right] = two_by_two_layout(area);
        // Rendering top and bottom arrows
        let active_area = if game.choice == Choice::Top {
            top_left
        } else {
            bottom_left
        };
        self::render_image_as_paragraph(
            "assets/arrow.png".to_string(),
            active_area,
            VerticalPosition::Center,
            None,
        )
        .centered()
        .render(active_area, buf);

        // Rendering food options
        self::render_image_as_paragraph(
            "assets/cheese.png".to_string(),
            top_right,
            VerticalPosition::Center,
            None,
        )
        .centered()
        .render(top_right, buf);
        self::render_image_as_paragraph(
            "assets/ratfood.png".to_string(),
            bottom_right,
            VerticalPosition::Center,
            None,
        )
        .centered()
        .render(bottom_right, buf);
    }
}

fn render_play(game: &Game, area: (Rect, Rect), buf: &mut Buffer) {
    let [left, center, right] = center_and_columns_layout(area.0);
    let left_column = Layout::vertical([Constraint::Length(2), Constraint::Fill(1)]).split(left);
    let right_column = Layout::vertical([Constraint::Length(2), Constraint::Fill(1)]).split(right);

    match game.mini_game.phase {
        crate::minigame::MiniGamePhase::Play => {
            render_mini_game_play(game, [left_column[1], center, right_column[1], area.1], buf)
        }
        crate::minigame::MiniGamePhase::Post => {
            render_mini_game_post(game, [left_column[1], center, right_column[1]], buf)
        }
    }
}

fn render_mini_game_play(game: &Game, areas: [Rect; 4], buf: &mut Buffer) {
    let (image, frame) = if game.mini_game.second_number == 0 {
        (
            format!(
                "assets/ratagotchi/game-idle{}.gif",
                game.ratagotchi.fitness_suffix()
            ),
            Some(game.tick_progress % 2),
        )
    } else {
        (
            format!(
                "assets/ratagotchi/game-showoff{}.png",
                game.ratagotchi.fitness_suffix()
            ),
            None,
        )
    };
    self::render_image_as_paragraph(image.to_string(), areas[1], VerticalPosition::Center, frame)
        .centered()
        .render(areas[1], buf);

    let selected_choice = if game.mini_game.current_pick == MiniGamePick::Higher {
        (true, false)
    } else {
        (false, true)
    };

    if game.mini_game.first_number != 0 {
        BigText::builder()
            .pixel_size(PixelSize::Full)
            .style(Style::new().white())
            .centered()
            .lines([game.mini_game.print_first_number().into()])
            .build()
            .render(areas[0], buf);
    }

    if game.mini_game.second_number != 0 {
        BigText::builder()
            .pixel_size(PixelSize::Full)
            .style(Style::new().white())
            .centered()
            .lines([game.mini_game.print_second_number().into()])
            .build()
            .render(areas[2], buf);
    }

    let choice_layout = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(34),
        Constraint::Fill(1),
        Constraint::Length(34),
        Constraint::Fill(1),
    ])
    .split(areas[3]);

    let first_choice_style = if selected_choice.0 {
        Style::new().black()
    } else {
        Style::new().white()
    };
    let first_choice_block = Block::new()
        .bg(if selected_choice.0 {
            Color::White
        } else {
            Color::default()
        })
        .fg(if selected_choice.0 {
            Color::Black
        } else {
            Color::default()
        });
    BigText::builder()
        .pixel_size(PixelSize::Quadrant)
        .style(first_choice_style)
        .centered()
        .lines(["Higher".to_string().into()])
        .block(first_choice_block)
        .build()
        .render(choice_layout[1], buf);

    let second_choice_style = if selected_choice.1 {
        Style::new().black()
    } else {
        Style::new().white()
    };
    let second_choice_block = Block::new()
        .bg(if selected_choice.1 {
            Color::White
        } else {
            Color::default()
        })
        .fg(if selected_choice.1 {
            Color::Black
        } else {
            Color::default()
        });
    BigText::builder()
        .pixel_size(PixelSize::Quadrant)
        .style(second_choice_style)
        .centered()
        .lines(["Lower".to_string().into()])
        .block(second_choice_block)
        .build()
        .render(choice_layout[3], buf);
}

fn render_mini_game_post(game: &Game, areas: [Rect; 3], buf: &mut Buffer) {
    let round_index = game.mini_game.round - 1;

    if let Some(value) = game.mini_game.scores[round_index] {
        if value {
            self::render_image_as_paragraph(
                format!(
                    "assets/ratagotchi/game-result-1{}.png",
                    game.ratagotchi.fitness_suffix()
                ),
                areas[1],
                VerticalPosition::Center,
                None,
            )
            .centered()
            .render(areas[1], buf);
        } else {
            self::render_image_as_paragraph(
                format!(
                    "assets/ratagotchi/game-result-0{}.png",
                    game.ratagotchi.fitness_suffix()
                ),
                areas[1],
                VerticalPosition::Center,
                None,
            )
            .centered()
            .render(areas[1], buf);
        }
        // Happy noises
    }
}

fn render_medicine(game: &Game, area: Rect, buf: &mut Buffer) {
    if game.is_refusing {
        self::render_image_as_paragraph(
            format!(
                "assets/ratagotchi/refusal{}.gif",
                game.ratagotchi.fitness_suffix()
            ),
            area,
            VerticalPosition::Center,
            Some(game.tick_progress % 2),
        )
        .centered()
        .render(area, buf);
    } else {
        let frame = if game.activity_ticks > 5 { 0 } else { 1 };
        self::render_image_as_paragraph(
            format!(
                "assets/ratagotchi/medicine{}.gif",
                game.ratagotchi.fitness_suffix()
            ),
            area,
            VerticalPosition::Center,
            Some(frame),
        )
        .centered()
        .render(area, buf);
    }
}

fn render_bath(game: &Game, area: Rect, buf: &mut Buffer) {
    let frame = if game.activity_ticks.is_multiple_of(2) {
        0
    } else {
        1
    };
    self::render_wave_over_image(
        format!(
            "assets/ratagotchi/idle{}.gif",
            game.ratagotchi.fitness_suffix()
        ),
        "assets/screen-wave.png".to_string(),
        area,
        VerticalPosition::Center,
        Some(frame),
        game.activity_ticks,
        buf,
    );
}

fn render_health(game: &Game, area: Rect, buf: &mut Buffer) {
    let [top_left, top_right, bottom_left, bottom_right] = two_by_two_layout(area);
    match game.stats_screen {
        RenderStats::Stats => {
            self::render_image_as_paragraph(
                "assets/ratagotchi/head.png".to_string(),
                top_left,
                VerticalPosition::Center,
                None,
            )
            .centered()
            .render(top_left, buf);
            BigText::builder()
                .pixel_size(PixelSize::Full)
                .style(Style::new().white())
                .centered()
                .lines([game.ratagotchi.print_age().into()])
                .build()
                .render(top_right, buf);

            self::render_image_as_paragraph(
                "assets/scale.png".to_string(),
                bottom_left,
                VerticalPosition::Center,
                None,
            )
            .centered()
            .render(bottom_left, buf);
            let two_rows = Layout::vertical([Constraint::Fill(1), Constraint::Fill(1)]);
            let weight_block = Block::new();
            let [upper, lower] = weight_block.inner(bottom_right).layout(&two_rows);
            BigText::builder()
                .pixel_size(PixelSize::Full)
                .style(Style::new().white())
                .centered()
                .lines([game.ratagotchi.print_weight().into()])
                .build()
                .render(upper, buf);
            BigText::builder()
                .pixel_size(PixelSize::Quadrant)
                .style(Style::new().white())
                .centered()
                .lines([game.ratagotchi.print_fitness().into()])
                .build()
                .render(lower, buf);
        }
        RenderStats::Discipline => {
            let bottom_row = render_stats_title(Line::from("Discipline"), area, buf);
            ProgressBar::default()
                .ratio(game.ratagotchi.discipline / 100.)
                .width(bottom_row.width / 2)
                .height(2)
                .bordered()
                .render(bottom_row, buf);
        }
        RenderStats::Hungry => {
            let bottom_row = render_stats_title(Line::from("Hungry"), area, buf);
            render_stats_hearts(game.ratagotchi.hunger, bottom_row, buf);
        }
        RenderStats::Happiness => {
            let bottom_row = render_stats_title(Line::from("Happiness"), area, buf);
            render_stats_hearts(game.ratagotchi.happiness, bottom_row, buf);
        }
    }
}

fn render_scold(game: &Game, area: Rect, buf: &mut Buffer) {
    let frame = if game.activity_ticks.is_multiple_of(2) {
        0
    } else {
        1
    };
    self::render_image_as_paragraph(
        format!(
            "assets/ratagotchi/scold{}.gif",
            game.ratagotchi.fitness_suffix()
        ),
        area,
        VerticalPosition::Center,
        Some(frame),
    )
    .centered()
    .render(area, buf);
}

fn render_attention(game: &Game, area: Rect, buf: &mut Buffer) {
    // Get low values
    let mut low_values = vec![];
    if game.ratagotchi.hunger < 20.0 {
        low_values.push(Span::from("Low hunger"));
    }
    if game.ratagotchi.health < 20.0 {
        low_values.push(Span::from("Low health"));
    }
    if game.ratagotchi.discipline < 20.0 {
        low_values.push(Span::from("Low discipline"));
    }
    if game.ratagotchi.happiness < 20.0 {
        low_values.push(Span::from("Low happiness"));
    }

    // Flash content
    let should_render = game.tick_progress.is_multiple_of(2);

    if low_values.is_empty() {
        let one_row = Layout::vertical([
            Constraint::Percentage(33),
            Constraint::Fill(1),
            Constraint::Percentage(33),
        ]);
        let block = Block::new();
        let layout: [Rect; 3] = block.inner(area).layout(&one_row);
        BigText::builder()
            .pixel_size(PixelSize::Full)
            .style(Style::new().white())
            .centered()
            .lines(["Healthy =)".to_string().into()])
            .build()
            .render(layout[1], buf);
    } else if should_render {
        let (layout, text_size) = if low_values.len() < 3 {
            // We need to stick to [Rect; 4], so we add two small rows at the bottom
            let two_rows = Layout::vertical([
                Constraint::Fill(1),
                Constraint::Fill(1),
                Constraint::Percentage(0),
                Constraint::Percentage(0),
            ]);
            let block = Block::new();
            (block.inner(area).layout(&two_rows), PixelSize::Full)
        } else {
            (two_by_two_layout(area), PixelSize::Quadrant)
        };

        for (i, value) in low_values.into_iter().enumerate() {
            let inner_layout =
                Layout::vertical([Constraint::Min(1), Constraint::Fill(1)]).split(layout[i]);

            BigText::builder()
                .pixel_size(text_size)
                .style(Style::new().white())
                .centered()
                .lines([value.into()])
                .build()
                .render(inner_layout[1], buf);
        }
    }
}

fn render_game_over(ratagotchi: &Ratagotchi, area: Rect, buf: &mut Buffer, game_over: &GameOver) {
    let columns_layout =
        Layout::horizontal([Constraint::Percentage(40), Constraint::Percentage(60)]).spacing(1);
    let block = Block::new();
    let [left_column, right_column] = block.inner(area).layout(&columns_layout);

    let (head_image, label_line, sublabel_line) = match game_over {
        GameOver::Retired => (
            "assets/ratagotchi/head.png".to_string(),
            Line::from("Retired".to_string()),
            None,
        ),
        GameOver::Dead(death_cause) => (
            "assets/ratagotchi/head.png".to_string(),
            Line::from("Death by".to_string()),
            match death_cause {
                DeathCause::Starvation => Some(Line::from("starvation".to_string())),
                DeathCause::Sickness => Some(Line::from("disease".to_string())),
            },
        ),
    };

    let text_height = if sublabel_line.is_some() { 6 } else { 3 };

    let left_column_layout = Layout::vertical([
        Constraint::Length(5),
        Constraint::Length(15),
        Constraint::Length(text_height),
        Constraint::Length(4),
        Constraint::Fill(2),
    ]);

    let [_, portrait, game_over_text, age_text, _] =
        Block::new().inner(left_column).layout(&left_column_layout);

    self::render_image_as_paragraph(head_image, portrait, VerticalPosition::Center, None)
        .centered()
        .render(portrait, buf);

    let mut lines = vec![label_line];
    lines.extend(sublabel_line);
    BigText::builder()
        .pixel_size(PixelSize::Sextant)
        .centered()
        .lines(lines)
        .build()
        .render(game_over_text, buf);

    let age_string = format!("Age: {}", ratagotchi.print_age());
    BigText::builder()
        .pixel_size(PixelSize::Sextant)
        .centered()
        .lines([Line::from(age_string)])
        .build()
        .render(age_text, buf);

    let right_column_layout = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(32),
        Constraint::Fill(2),
    ]);

    let [_, stats, _] = Block::new()
        .inner(right_column)
        .layout(&right_column_layout);

    let (dob_date, dob_time) = (
        ratagotchi.birth.date_naive(),
        ratagotchi.birth.time().trunc_subsecs(0),
    );

    BigText::builder()
        .pixel_size(PixelSize::Sextant)
        .centered()
        .lines([
            Line::from("DOB"),
            format!("{}", dob_date).into(),
            format!("{}", dob_time).into(),
            Line::from(""),
            Line::from("Weight at birth"),
            format!("{:.1} g", ratagotchi.birth_weight).into(),
            Line::from(""),
            Line::from(match game_over {
                GameOver::Retired => "Retirement weight",
                GameOver::Dead(_) => "Final weight",
            }),
            ratagotchi.print_weight().into(),
            ratagotchi.print_fitness().into(),
        ])
        .build()
        .render(stats, buf);
}

fn render_hall_of_fame(game: &Game, area: Rect, buf: &mut Buffer) {
    let title = Line::from(" Ratagotchi ".bold());
    let layout = Layout::vertical([
        Constraint::Length(5),
        Constraint::Fill(1),
        Constraint::Length(5),
    ])
    .spacing(1);

    let block = Block::bordered()
        .title(title.centered())
        .title_bottom(get_hof_instructions())
        .border_set(border::THICK);

    let [_, main, _] = block.inner(area).layout(&layout);

    // Render outer border
    block.render(area, buf);

    let columns_layout =
        Layout::horizontal([Constraint::Length(13), Constraint::Fill(1)]).spacing(1);
    let block = Block::bordered().border_set(border::THICK);
    let [left_column, right_column] = block.inner(main).layout(&columns_layout);
    let Some(hall_of_fame) = &game.hall_of_fame else {
        return;
    };
    let items: Vec<String> = hall_of_fame
        .iter()
        .map(|u| u.birth.date_naive().to_string())
        .collect();
    Block::bordered()
        .border_set(border::THICK)
        .render(right_column, buf);
    let tabs = List::new(items)
        .block(block)
        .highlight_style(Style::default().bold());

    let mut list_state = ListState::default();
    list_state.select(Some(game.hall_of_fame_index));
    StatefulWidget::render(tabs, left_column, buf, &mut list_state);

    if let Some(selected) = hall_of_fame.get(game.hall_of_fame_index)
        && let Some(game_over) = &selected.is_over
    {
        render_game_over(selected, right_column, buf, game_over);
    }
}
