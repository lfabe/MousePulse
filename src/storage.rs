//! Each flush is atomic. Profiles only hold small metadata and preferences,
//! while day rows are written once per changed day, never once per report.
use crate::model::{Day, Device, State};
use chrono::NaiveDate;
use rusqlite::{params, types::Type, Connection, Error, OptionalExtension, Result};
use serde::{de::DeserializeOwned, Serialize};
use std::{collections::BTreeSet, path::Path};

pub struct Store {
    db: Connection,
}

fn encode<T: Serialize>(data: &T) -> Result<String> {
    serde_json::to_string(data).map_err(|e| Error::ToSqlConversionFailure(e.into()))
}

fn decode<T: DeserializeOwned>(json: &str) -> Result<T> {
    serde_json::from_str(json).map_err(|e| Error::FromSqlConversionFailure(0, Type::Text, e.into()))
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA secure_delete = ON;
             PRAGMA cache_size = -256;
             CREATE TABLE IF NOT EXISTS settings (
               id INTEGER PRIMARY KEY CHECK (id = 1), body TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS profiles (
               id TEXT PRIMARY KEY, body TEXT NOT NULL
             ) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS days (
               device TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
               day TEXT NOT NULL, body TEXT NOT NULL,
               PRIMARY KEY (device, day)
             ) WITHOUT ROWID;",
        )?;
        Ok(Self { db })
    }

    pub fn load(&self) -> Result<State> {
        let tx = self.db.unchecked_transaction()?;
        let mut state = State::default();
        if let Some(json) = tx
            .query_row("SELECT body FROM settings", [], |row| {
                row.get::<_, String>(0)
            })
            .optional()?
        {
            state.settings = decode(&json)?;
        }
        {
            let mut stmt = tx.prepare("SELECT id, body FROM profiles")?;
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                let device: Device = decode(&row.get::<_, String>(1)?)?;
                state.devices.insert(row.get(0)?, device);
            }
        }
        {
            let mut stmt = tx.prepare("SELECT device, day, body FROM days")?;
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                let id: String = row.get(0)?;
                let day: NaiveDate =
                    row.get::<_, String>(1)?
                        .parse()
                        .map_err(|e: chrono::ParseError| {
                            Error::FromSqlConversionFailure(1, Type::Text, e.into())
                        })?;
                let value: Day = decode(&row.get::<_, String>(2)?)?;
                if let Some(device) = state.devices.get_mut(&id) {
                    device.history.days.insert(day, value);
                }
            }
        }
        tx.commit()?;
        Ok(state)
    }

    pub fn save(&mut self, state: &State) -> Result<()> {
        let tx = self.db.transaction()?;
        tx.execute(
            "INSERT INTO settings VALUES (1, ?1) ON CONFLICT(id)
             DO UPDATE SET body = excluded.body WHERE body <> excluded.body",
            [encode(&state.settings)?],
        )?;
        let known: BTreeSet<String> = tx
            .prepare("SELECT id FROM profiles")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_>>()?;
        for id in &known {
            if !state.devices.contains_key(id) {
                tx.execute("DELETE FROM profiles WHERE id = ?1", [id])?;
            }
        }
        for (id, device) in &state.devices {
            tx.execute(
                "INSERT INTO profiles VALUES (?1, ?2) ON CONFLICT(id)
                 DO UPDATE SET body = excluded.body WHERE body <> excluded.body",
                params![id, encode(device)?],
            )?;
            let purge = device.history.purge.get();
            if purge {
                tx.execute("DELETE FROM days WHERE device = ?1", [id])?;
            }
            let new_profile = !known.contains(id);
            let mut write = tx.prepare_cached("INSERT OR REPLACE INTO days VALUES (?1, ?2, ?3)")?;
            for (day, entry) in &device.history.days {
                if entry.dirty.get() || new_profile || purge {
                    write.execute(params![id, day.to_string(), encode(entry)?])?;
                }
            }
        }
        tx.commit()?;
        // Never lose a pending change on a full disk or failed transaction.
        for device in state.devices.values() {
            device.history.purge.set(false);
            for day in device.history.days.values() {
                day.dirty.set(false);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Counts, Input};

    const NOW: i64 = 1_740_000_000_000;

    fn memory() -> Store {
        Store::open(Path::new(":memory:")).unwrap()
    }

    #[test]
    fn upgrade_enables_photo_shortcut_and_remembers_opt_out() -> Result<()> {
        let mut db = memory();
        db.db.execute(
            "INSERT INTO settings VALUES (1, ?1)",
            [r#"{"theme":"dark","autostart":true,"idle_secs":45}"#],
        )?;
        let mut state = db.load()?;
        assert!(state.settings.open_logi_options);
        state.settings.open_logi_options = false;
        db.save(&state)?;
        let saved = db.load()?.settings;
        assert!(!saved.open_logi_options);
        assert_eq!(saved.theme, "dark");
        assert!(saved.autostart);
        assert_eq!(saved.idle_secs, 45);
        Ok(())
    }

    #[test]
    fn restore_independent_tabs_and_hidden_history_and_theme() -> Result<()> {
        let mut db = memory();
        assert!(db.load()?.devices.is_empty());
        let mut state = State::demo(NOW);
        state.devices.insert("other".into(), Device::default());
        let d = state.devices.get_mut("demo").unwrap();
        let before = d.cycle();
        let hover = d.hover.clone();
        d.panel.reverse();
        d.panel.retain(|id| id != "active_cycle");
        let reordered = d.panel.clone();
        state.settings.theme = "light".into();
        db.save(&state)?;
        let mut restored = db.load()?;
        assert_eq!(restored.settings.theme, "light");
        let d = restored.devices.get_mut("demo").unwrap();
        assert_eq!(d.panel, reordered);
        assert_eq!(d.hover, hover);
        d.panel = crate::catalog::defaults();
        assert_eq!(d.hover, hover);
        assert_eq!(d.cycle().active_ms, before.active_ms);
        d.hover.clear();
        db.save(&restored)?;
        let after = db.load()?;
        assert!(after.devices["demo"].hover.is_empty());
        assert_eq!(after.devices["other"].hover, hover);
        assert_eq!(after.devices["demo"].remaining_days(NOW), Some(300));
        Ok(())
    }

    #[test]
    fn restore_wheel_remainder_and_alerts_but_never_bridge_restarts() -> Result<()> {
        let mut db = memory();
        let mut state = State::default();
        let d = state.devices.entry("a".into()).or_default();
        d.connect(true, NOW);
        let e = Input {
            wheel: 60,
            ..Input::default()
        };
        d.input(e, 100, NOW, 30);
        d.input(
            Input {
                up: 1,
                ..Input::default()
            },
            200,
            NOW + 100,
            30,
        );
        assert_eq!(d.battery(Some(20), None, NOW, &[20]), Some(20));
        db.save(&state)?;
        let mut restored = db.load()?;
        let d = restored.devices.get_mut("a").unwrap();
        assert!(!d.connected);
        d.input(e, 300, NOW + 200, 30);
        d.connect(true, NOW + 300);
        assert_eq!(d.battery(Some(19), None, NOW + 300, &[20]), None);
        assert_eq!(d.cycle().active_ms, 100);
        assert_eq!(d.cycle().up, 1);
        assert_eq!(d.total().reconnects, 0);
        Ok(())
    }

    #[test]
    fn flush_updates_just_dirty_days_and_clears_all_history() -> Result<()> {
        let mut db = memory();
        let mut state = State::demo(NOW);
        db.save(&state)?;
        let writes = db.db.total_changes();
        db.save(&state)?;
        assert_eq!(db.db.total_changes(), writes);
        let d = state.devices.get_mut("demo").unwrap();
        d.input(
            Input {
                down: 1,
                ..Input::default()
            },
            1,
            NOW + 1,
            30,
        );
        db.save(&state)?;
        assert_eq!(db.db.total_changes(), writes + 2, "one profile, one day");
        state.clear(NOW);
        db.save(&state)?;
        let after = db.load()?;
        let d = &after.devices["demo"];
        assert_eq!(d.total(), Counts::default());
        assert_eq!(d.last_input, None);
        assert_eq!(d.level, None);
        assert_eq!(d.replacements, 0);
        assert_eq!(d.panel, crate::catalog::defaults());
        assert!(d.history.days.is_empty());
        Ok(())
    }

    #[test]
    fn failed_transaction_preserves_dirty_data_for_next_flush() -> Result<()> {
        let mut db = memory();
        let mut state = State::default();
        state.devices.insert("a".into(), Device::default());
        db.save(&state)?;
        state
            .devices
            .get_mut("a")
            .unwrap()
            .battery(Some(65), None, NOW, &[]);
        db.db.execute_batch(
            "CREATE TRIGGER reject BEFORE INSERT ON days
                              BEGIN SELECT RAISE(ABORT, 'write failure'); END;",
        )?;
        assert!(db.save(&state).is_err());
        assert_eq!(db.load()?.devices["a"].measured, None);
        db.db.execute_batch("DROP TRIGGER reject;")?;
        db.save(&state)?;
        assert_eq!(db.load()?.devices["a"].history.days.len(), 1);
        Ok(())
    }
}
