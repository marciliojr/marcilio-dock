use std::cell::RefCell;
use std::rc::Rc;

use crate::config::{load, Config};
use crate::wm::ClientWindow;

pub struct Session {
    pub config: RefCell<Config>,
    pub windows: RefCell<Vec<ClientWindow>>,
}

impl Session {
    pub fn load() -> Rc<Self> {
        Rc::new(Self {
            config: RefCell::new(load()),
            windows: RefCell::new(Vec::new()),
        })
    }

    pub fn edit(&self, change: impl FnOnce(&mut Config)) -> Config {
        let mut cfg = self.config.borrow_mut();
        change(&mut cfg);
        let clean = cfg.clone().sanitized();
        *cfg = clean.clone();
        if let Err(err) = cfg.save() {
            tracing::error!(%err, "não salvei a configuração");
        }
        clean
    }
}
