//! The focus toggle (FT): a window-focus change between the game and the app's panel or menu.
//! It never sends a key (FT3). Opening a panel never enters `Panel` (FT5).

use crate::game::{classify, GameState};
use crate::platform::Platform;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FocusState {
    #[default]
    Game,
    Panel,
    Menu,
}

/// What the application does with its windows after a transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusEffect {
    Nothing,
    /// Make the panel focusable and focus it.
    FocusPanel,
    /// Restore the panel's no-activate state (focus went back to the game).
    RestoreNoActivate,
    /// Close the panel (focus went back to the game).
    ClosePanel,
    OpenMenu,
    /// Close the menu (focus went back to the game).
    CloseMenu,
}

#[derive(Debug, Default)]
pub struct Focus {
    state: FocusState,
    game: Option<u64>,
}

impl Focus {
    pub fn state(&self) -> FocusState {
        self.state
    }

    /// The game window remembered from the last foreground check that matched SH1.
    pub fn game_window(&self) -> Option<u64> {
        self.game
    }

    /// Called on every foreground check.
    pub fn note_foreground(&mut self, p: &dyn Platform) {
        if classify(p.foreground().as_ref()) == GameState::Poe2 {
            self.note_game(p.foreground_handle());
        }
    }

    /// The same with the foreground already read: the game is in front with this handle.
    pub fn note_game(&mut self, handle: Option<u64>) {
        if let Some(h) = handle {
            self.game = Some(h);
        }
    }

    /// The focused panel or bubble lost keyboard focus without the toggle (the player clicked
    /// back into the game, or the system refused to bring it to the front): the state follows,
    /// without moving any window. Returns whether it was focused.
    pub fn lost(&mut self) -> bool {
        let was = self.state == FocusState::Panel;
        if was {
            self.state = FocusState::Game;
        }
        was
    }

    /// Gives focus back to the game window, if it still exists; otherwise focus is released.
    fn back_to_game(&mut self, p: &mut dyn Platform) {
        self.state = FocusState::Game;
        if let Some(h) = self.game {
            if p.window_exists(h) {
                let _ = p.focus_window(h);
            } else {
                self.game = None;
            }
        }
    }

    /// The focus hotkey (FT1).
    pub fn toggle(&mut self, panel_open: bool, p: &mut dyn Platform) -> FocusEffect {
        match self.state {
            FocusState::Game if panel_open => {
                self.state = FocusState::Panel;
                FocusEffect::FocusPanel
            }
            FocusState::Game => {
                self.state = FocusState::Menu;
                FocusEffect::OpenMenu
            }
            FocusState::Panel => {
                self.back_to_game(p);
                FocusEffect::RestoreNoActivate
            }
            FocusState::Menu => {
                self.back_to_game(p);
                FocusEffect::CloseMenu
            }
        }
    }

    /// Esc in a focused panel or menu (FT2, LK1, FM1): focus goes back to the game and the
    /// panel or menu closes.
    pub fn escape(&mut self, _locked: bool, p: &mut dyn Platform) -> FocusEffect {
        match self.state {
            FocusState::Game => FocusEffect::Nothing,
            FocusState::Panel => {
                self.back_to_game(p);
                FocusEffect::ClosePanel
            }
            FocusState::Menu => {
                self.back_to_game(p);
                FocusEffect::CloseMenu
            }
        }
    }

    /// The panel closed (Close control, a new capture into a menu, …).
    pub fn panel_closed(&mut self, p: &mut dyn Platform) {
        if self.state == FocusState::Panel {
            self.back_to_game(p);
        }
    }

    /// The menu closed by itself (lost focus, a capture opened a panel).
    pub fn menu_closed(&mut self, p: &mut dyn Platform) {
        if self.state == FocusState::Menu {
            self.back_to_game(p);
        }
    }

    /// Return to the game from the panel's own control (`focus_game`).
    pub fn focus_game(&mut self, p: &mut dyn Platform) -> FocusEffect {
        if self.state == FocusState::Game {
            return FocusEffect::Nothing;
        }
        let menu = self.state == FocusState::Menu;
        self.back_to_game(p);
        if menu {
            FocusEffect::CloseMenu
        } else {
            FocusEffect::RestoreNoActivate
        }
    }
}
