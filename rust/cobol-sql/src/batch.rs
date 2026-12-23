//! The database of a batch run: its tables are files in the working
//! directory (or where the port is told), read when the run starts and
//! written back when it ends, as the rows its last commit left.

use crate::{Db, Host, Into};
use std::io;
use std::path::{Path, PathBuf};

pub struct Database {
    pub db: Db,
    /// A table's image, and where it is.
    files: Vec<(String, PathBuf)>,
}

impl Database {
    /// `definition` as `Db::parse` takes it, each table's image named; a
    /// table whose image `path` does not have is stopped.
    pub fn open(definition: &str, path: &dyn Fn(&str) -> PathBuf) -> Result<Database, String> {
        let mut files = Vec::new();
        let mut text = String::new();
        for line in definition.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            if let ["table", name, file] = words.as_slice() {
                let at = path(file);
                let image = if at.exists() { file } else { "-" };
                text += &format!("table {name} {image}\n");
                files.push((name.to_string(), at));
            } else {
                text += &format!("{line}\n");
            }
        }
        let read = |file: &str| {
            let at = path(file);
            std::fs::read(&at).map_err(|e| format!("{}: {e}", Path::display(&at)))
        };
        let db = Db::parse(&text, &read)?;
        Ok(Database { db, files })
    }

    /// Run one statement; its SQLCODE. The rest is in `db.sqlca`.
    pub fn sql(&mut self, text: &str, hosts: &[Host], into: &mut [Into]) -> i32 {
        self.db.execute(text, hosts, into);
        self.db.sqlca.code()
    }

    /// The run ended as it should: commit, and write the tables back, once.
    pub fn close(&mut self) -> io::Result<()> {
        self.db.commit();
        for (name, at) in std::mem::take(&mut self.files) {
            let table = self.db.tables().find(|t| t.name == name);
            if let Some(image) = table.and_then(|t| t.image()) {
                std::fs::write(at, image)?;
            }
        }
        Ok(())
    }
}

/// A port's run ends when its database goes, however it stopped; one that
/// panicked leaves the tables as they were.
impl Drop for Database {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.close().expect("the tables written");
        }
    }
}
