//! Database console for SQLite, PostgreSQL and MySQL, through their command-line
//! clients (sqlite3, psql, mysql), so SleepGo needs no database drivers.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use eframe::egui::{self, Color32, Key, KeyboardShortcut, Modifiers, RichText, ScrollArea};
use url::Url;

use crate::tools;

const MAX_ROWS: usize = 1000;
/// Unit and record separators keep tabs and newlines inside values intact.
const COL_SEP: &str = "\x1f";
const ROW_SEP: &str = "\x1e";

#[derive(Debug, PartialEq)]
enum Engine {
    Sqlite(PathBuf),
    Postgres(String),
    Mysql { host: String, port: Option<u16>, user: String, password: String, database: String },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct QueryResult {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

enum Purpose {
    Tables,
    Query,
}

enum Msg {
    Done(Purpose, Result<QueryResult, String>),
}

pub struct Database {
    url: String,
    sql: String,
    tables: Vec<String>,
    result: Option<QueryResult>,
    message: String,
    error: bool,
    busy: bool,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}

impl Default for Database {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self { url: String::new(), sql: String::new(), tables: Vec::new(), result: None, message: String::new(), error: false, busy: false, tx, rx }
    }
}

fn engine(url: &str, root: &Path) -> Result<Engine, String> {
    let url = url.trim();
    if url.starts_with("postgres://") || url.starts_with("postgresql://") {
        return Ok(Engine::Postgres(url.to_owned()));
    }
    if url.starts_with("mysql://") {
        let u = Url::parse(url).map_err(|e| e.to_string())?;
        let decode = |s: &str| url::form_urlencoded::parse(s.as_bytes()).map(|(k, v)| format!("{k}{v}")).collect::<String>();
        return Ok(Engine::Mysql {
            host: u.host_str().unwrap_or("127.0.0.1").to_owned(),
            port: u.port(),
            user: decode(u.username()),
            password: u.password().map(decode).unwrap_or_default(),
            database: u.path().trim_start_matches('/').to_owned(),
        });
    }
    let path = url.trim_start_matches("sqlite://").trim_start_matches("sqlite:");
    if path.is_empty() {
        return Err("Enter a SQLite file, postgres:// or mysql:// URL".to_owned());
    }
    let path = Path::new(path);
    Ok(Engine::Sqlite(if path.is_absolute() { path.to_owned() } else { root.join(path) }))
}

fn tables_query(engine: &Engine) -> &'static str {
    match engine {
        Engine::Sqlite(_) => "SELECT name FROM sqlite_master WHERE type IN ('table','view') ORDER BY name;",
        Engine::Postgres(_) => {
            "SELECT table_schema || '.' || table_name FROM information_schema.tables \
             WHERE table_schema NOT IN ('pg_catalog','information_schema') ORDER BY 1;"
        }
        Engine::Mysql { .. } => "SHOW TABLES;",
    }
}

fn select_all(engine: &Engine, table: &str) -> String {
    match engine {
        Engine::Sqlite(_) => format!("SELECT * FROM \"{}\" LIMIT 100;", table.replace('"', "\"\"")),
        Engine::Postgres(_) => format!("SELECT * FROM {table} LIMIT 100;"),
        Engine::Mysql { .. } => format!("SELECT * FROM `{}` LIMIT 100;", table.replace('`', "``")),
    }
}

/// Runs `sql` and parses the client's delimited output.
fn execute(engine: &Engine, sql: &str) -> Result<QueryResult, String> {
    let (mut cmd, mysql) = match engine {
        Engine::Sqlite(path) => {
            let mut c = Command::new(tools::resolve("sqlite3"));
            c.args(["-batch", "-header", "-separator", COL_SEP, "-newline", ROW_SEP]).arg(path).arg(sql);
            (c, false)
        }
        Engine::Postgres(url) => {
            let mut c = Command::new(tools::resolve("psql"));
            c.arg(url).args(["-X", "-q", "-A", "-F", COL_SEP, "-R", ROW_SEP, "-P", "footer=off", "-v", "ON_ERROR_STOP=1", "-c", sql]);
            (c, false)
        }
        Engine::Mysql { host, port, user, password, database } => {
            let mut c = Command::new(tools::resolve("mysql"));
            c.args(["--batch", "-h", host]);
            if let Some(port) = port {
                c.arg("-P").arg(port.to_string());
            }
            if !user.is_empty() {
                c.args(["-u", user]);
            }
            if !database.is_empty() {
                c.arg(database);
            }
            // Passing the password by environment keeps it out of the process list.
            c.env("MYSQL_PWD", password).args(["-e", sql]);
            (c, true)
        }
    };
    let (ok, out, err) = tools::run_capture(&mut cmd);
    if !ok || (!err.trim().is_empty() && out.is_empty()) {
        return Err(err.trim().to_owned());
    }
    Ok(if mysql { parse_mysql(&out) } else { parse_delimited(&out) })
}

fn parse_delimited(out: &str) -> QueryResult {
    let mut records = out.split(ROW_SEP).map(|r| r.trim_start_matches('\n')).filter(|r| !r.is_empty());
    let columns: Vec<String> = records.next().map(|h| h.split(COL_SEP).map(str::to_owned).collect()).unwrap_or_default();
    let rows = records.take(MAX_ROWS).map(|r| r.split(COL_SEP).map(str::to_owned).collect()).collect();
    QueryResult { columns, rows }
}

/// `mysql --batch`: tab-separated, with `\t`, `\n` and `\\` escaped.
fn parse_mysql(out: &str) -> QueryResult {
    let unescape = |s: &str| s.replace("\\t", "\t").replace("\\n", "\n").replace("\\\\", "\\");
    let mut lines = out.lines();
    let columns: Vec<String> = lines.next().map(|h| h.split('\t').map(unescape).collect()).unwrap_or_default();
    let rows = lines.take(MAX_ROWS).map(|l| l.split('\t').map(unescape).collect()).collect();
    QueryResult { columns, rows }
}

impl Database {
    fn run(&mut self, root: &Path, sql: String, purpose: Purpose, ctx: &egui::Context) {
        let engine = match engine(&self.url, root) {
            Ok(e) => e,
            Err(e) => {
                self.message = e;
                self.error = true;
                return;
            }
        };
        let sql = match purpose {
            Purpose::Tables => tables_query(&engine).to_owned(),
            Purpose::Query => sql,
        };
        self.busy = true;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        thread::spawn(move || {
            let _ = tx.send(Msg::Done(purpose, execute(&engine, &sql)));
            ctx.request_repaint();
        });
    }

    fn poll(&mut self) {
        while let Ok(Msg::Done(purpose, result)) = self.rx.try_recv() {
            self.busy = false;
            match (purpose, result) {
                (_, Err(e)) => {
                    self.message = e;
                    self.error = true;
                }
                (Purpose::Tables, Ok(r)) => {
                    self.tables = r.rows.into_iter().filter_map(|row| row.into_iter().next()).collect();
                    self.message = format!("Connected — {} tables", self.tables.len());
                    self.error = false;
                }
                (Purpose::Query, Ok(r)) => {
                    self.message = if r.columns.is_empty() { "OK".to_owned() } else { format!("{} rows", r.rows.len()) };
                    self.error = false;
                    self.result = Some(r);
                }
            }
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, root: &Path) {
        self.poll();
        let ctx = ui.ctx().clone();
        let mut connect = false;
        let mut query: Option<String> = None;
        ui.horizontal(|ui| {
            ui.label("Data source:");
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.url)
                    .hint_text("app.db  ·  postgres://user:pass@localhost/db  ·  mysql://user:pass@localhost/db")
                    .desired_width(460.0),
            );
            connect |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            connect |= ui.button("Connect").clicked();
            if self.busy {
                ui.spinner();
            }
            let color = if self.error { Color32::from_rgb(240, 90, 90) } else { ui.visuals().weak_text_color() };
            ui.colored_label(color, &self.message);
        });
        ui.separator();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(180.0);
                ui.strong("Tables");
                ScrollArea::vertical().id_salt("db-tables").max_height(ui.available_height()).show(ui, |ui| {
                    for table in &self.tables {
                        if ui.selectable_label(false, table).clicked() {
                            if let Ok(engine) = engine(&self.url, root) {
                                self.sql = select_all(&engine, table);
                                query = Some(self.sql.clone());
                            }
                        }
                    }
                });
            });
            ui.separator();
            ui.vertical(|ui| {
                let editor = ui
                    .add(egui::TextEdit::multiline(&mut self.sql).code_editor().hint_text("SELECT … (⌘↩ to run)").desired_rows(4).desired_width(f32::INFINITY));
                let run_key = KeyboardShortcut::new(Modifiers::COMMAND, Key::Enter);
                let shortcut = editor.has_focus() && ui.input_mut(|i| i.consume_shortcut(&run_key));
                if ui.button("Run").clicked() || shortcut {
                    query = Some(self.sql.clone());
                }
                if let Some(result) = &self.result {
                    ScrollArea::both().id_salt("db-result").auto_shrink(false).show(ui, |ui| {
                        egui::Grid::new("db-grid").striped(true).show(ui, |ui| {
                            for c in &result.columns {
                                ui.strong(c);
                            }
                            ui.end_row();
                            for row in &result.rows {
                                for cell in row {
                                    let short: String = cell.chars().take(80).collect();
                                    ui.label(RichText::new(short).monospace()).on_hover_text(cell);
                                }
                                ui.end_row();
                            }
                        });
                    });
                }
            });
        });
        if connect {
            self.run(root, String::new(), Purpose::Tables, &ctx);
        }
        if let Some(sql) = query.filter(|s| !s.trim().is_empty()) {
            self.run(root, sql, Purpose::Query, &ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_urls() {
        let root = Path::new("/p");
        assert_eq!(engine("app.db", root), Ok(Engine::Sqlite("/p/app.db".into())));
        assert_eq!(engine("sqlite:/tmp/x.db", root), Ok(Engine::Sqlite("/tmp/x.db".into())));
        assert_eq!(engine("postgres://u@h/db", root), Ok(Engine::Postgres("postgres://u@h/db".into())));
        assert_eq!(
            engine("mysql://root:p%40ss@db:3307/shop", root),
            Ok(Engine::Mysql { host: "db".into(), port: Some(3307), user: "root".into(), password: "p@ss".into(), database: "shop".into() })
        );
        assert!(engine("  ", root).is_err());
    }

    #[test]
    fn parses_client_output() {
        let r = parse_delimited("id\x1fname\x1e1\x1fa\nb\x1e2\x1fc\x1e");
        assert_eq!(r.columns, ["id", "name"]);
        assert_eq!(r.rows, [["1", "a\nb"], ["2", "c"]]);
        let r = parse_mysql("id\tnote\n1\tx\\ty\n");
        assert_eq!(r.rows, [["1", "x\ty"]]);
    }

    /// Uses the sqlite3 CLI: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn sqlite_round_trip() {
        let path = std::env::temp_dir().join(format!("sleepgo-db-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let engine = Engine::Sqlite(path.clone());
        execute(&engine, "CREATE TABLE users(id INTEGER, name TEXT); INSERT INTO users VALUES (1, 'ana'), (2, 'b|c');").unwrap();
        let tables = execute(&engine, tables_query(&engine)).unwrap();
        assert_eq!(tables.rows, [["users"]]);
        let r = execute(&engine, &select_all(&engine, "users")).unwrap();
        assert_eq!(r.columns, ["id", "name"]);
        assert_eq!(r.rows, [["1", "ana"], ["2", "b|c"]]);
        assert!(execute(&engine, "SELECT * FROM missing;").is_err());
        let _ = std::fs::remove_file(&path);
    }
}
