//! The SQL the model takes, parsed: single-table SELECT, INSERT, UPDATE and
//! DELETE, and OPEN (with its cursor's query), FETCH, CLOSE, COMMIT and
//! ROLLBACK. A host variable is a `?`, as in JDBC or ODBC; the values come
//! with the statement.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr {
    Column(String),
    /// The n-th `?`.
    Host(usize),
    Text(Vec<u8>),
    Integer(i128),
    /// `TRIM(x)`: without its leading and trailing blanks.
    Trim(Box<Expr>),
    /// `TIMESTAMP_FORMAT(x, 'format')`.
    TimestampFormat(Box<Expr>, String),
    CurrentDate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

impl Relation {
    pub fn sign(self) -> &'static str {
        match self {
            Relation::Equal => "=",
            Relation::NotEqual => "<>",
            Relation::Less => "<",
            Relation::LessOrEqual => "<=",
            Relation::Greater => ">",
            Relation::GreaterOrEqual => ">=",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Condition {
    Compare(Relation, Expr, Expr),
    Like(Expr, Expr),
    And(Box<Condition>, Box<Condition>),
    Or(Box<Condition>, Box<Condition>),
    Not(Box<Condition>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    /// `COUNT(*)`, or `COUNT(1)`: every row.
    Count,
    Of(Expr),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    pub items: Vec<Item>,
    pub table: String,
    pub filter: Option<Condition>,
    /// Columns, and whether descending.
    pub order: Vec<(String, bool)>,
    /// FETCH FIRST n ROWS ONLY.
    pub first: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Statement {
    Select(Query),
    Insert {
        table: String,
        columns: Vec<String>,
        values: Vec<Expr>,
    },
    Update {
        table: String,
        sets: Vec<(String, Expr)>,
        filter: Option<Condition>,
    },
    Delete {
        table: String,
        filter: Option<Condition>,
    },
    /// `OPEN c FOR SELECT ...`: the query its DECLARE CURSOR gives it.
    Open(String, Query),
    Fetch(String),
    Close(String),
    Commit,
    Rollback,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Word(String),
    Text(Vec<u8>),
    Sign(&'static str),
}

const SIGNS: [&str; 12] = [
    "<>", "<=", ">=", "!=", "(", ")", ",", "=", "<", ">", "?", "*",
];

fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c == b'\'' {
            let mut value = Vec::new();
            i += 1;
            loop {
                match bytes.get(i) {
                    None => return Err("a string without its end".into()),
                    Some(b'\'') if bytes.get(i + 1) == Some(&b'\'') => {
                        value.push(b'\'');
                        i += 2;
                    }
                    Some(b'\'') => break,
                    Some(&b) => {
                        value.push(b);
                        i += 1;
                    }
                }
            }
            i += 1;
            out.push(Token::Text(value));
        } else if c.is_ascii_alphanumeric() {
            let word = |b: &u8| b.is_ascii_alphanumeric() || b"_-.".contains(b);
            let n = bytes[i..].iter().take_while(|b| word(b)).count();
            out.push(Token::Word(text[i..i + n].to_ascii_uppercase()));
            i += n;
        } else if let Some(sign) = SIGNS.iter().find(|s| bytes[i..].starts_with(s.as_bytes())) {
            out.push(Token::Sign(sign));
            i += sign.len();
        } else {
            return Err(format!("cannot read {:?}", &text[i..]));
        }
    }
    Ok(out)
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    hosts: usize,
}

impl Parser {
    fn is_word(&self, ahead: usize, word: &str) -> bool {
        matches!(self.tokens.get(self.at + ahead), Some(Token::Word(w)) if w == word)
    }
    fn is_sign(&self, ahead: usize, sign: &str) -> bool {
        matches!(self.tokens.get(self.at + ahead), Some(Token::Sign(s)) if *s == sign)
    }
    fn word(&mut self, word: &str) -> bool {
        let found = self.is_word(0, word);
        self.at += usize::from(found);
        found
    }
    fn sign(&mut self, sign: &str) -> bool {
        let found = self.is_sign(0, sign);
        self.at += usize::from(found);
        found
    }
    fn wrong<T>(&self, wanted: &str) -> Result<T, String> {
        Err(format!(
            "{wanted} expected at {:?}",
            self.tokens.get(self.at)
        ))
    }
    fn words(&mut self, words: &[&str]) -> Result<(), String> {
        for w in words {
            if !self.word(w) {
                return self.wrong(w);
            }
        }
        Ok(())
    }
    fn need(&mut self, sign: &str) -> Result<(), String> {
        if self.sign(sign) {
            Ok(())
        } else {
            self.wrong(sign)
        }
    }
    fn name(&mut self) -> Result<String, String> {
        match self.tokens.get(self.at) {
            Some(Token::Word(w)) if !w.starts_with(|c: char| c.is_ascii_digit()) => {
                self.at += 1;
                Ok(w.clone())
            }
            _ => self.wrong("a name"),
        }
    }

    fn list<T>(&mut self, one: fn(&mut Parser) -> Result<T, String>) -> Result<Vec<T>, String> {
        let mut out = vec![one(self)?];
        while self.sign(",") {
            out.push(one(self)?);
        }
        Ok(out)
    }

    fn expr(&mut self) -> Result<Expr, String> {
        if self.sign("?") {
            self.hosts += 1;
            return Ok(Expr::Host(self.hosts - 1));
        }
        match self.tokens.get(self.at).cloned() {
            Some(Token::Text(t)) => {
                self.at += 1;
                Ok(Expr::Text(t))
            }
            Some(Token::Word(w)) if w.starts_with(|c: char| c.is_ascii_digit()) => {
                self.at += 1;
                w.parse()
                    .map(Expr::Integer)
                    .map_err(|_| format!("number {w}"))
            }
            Some(Token::Word(w)) if w == "CURRENT" && self.is_word(1, "DATE") => {
                self.at += 2;
                Ok(Expr::CurrentDate)
            }
            Some(Token::Word(w)) if self.is_sign(1, "(") => {
                self.at += 2;
                let x = Box::new(self.expr()?);
                let out = match w.as_str() {
                    "TRIM" => Expr::Trim(x),
                    "TIMESTAMP_FORMAT" => {
                        self.need(",")?;
                        let Expr::Text(format) = self.expr()? else {
                            return Err("a TIMESTAMP_FORMAT format that is not a literal".into());
                        };
                        Expr::TimestampFormat(x, String::from_utf8_lossy(&format).into())
                    }
                    other => return Err(format!("function {other}")),
                };
                self.need(")")?;
                Ok(out)
            }
            _ => self.name().map(Expr::Column),
        }
    }

    fn condition(&mut self) -> Result<Condition, String> {
        let mut left = self.term()?;
        while self.word("OR") {
            left = Condition::Or(Box::new(left), Box::new(self.term()?));
        }
        Ok(left)
    }

    fn term(&mut self) -> Result<Condition, String> {
        let mut left = self.factor()?;
        while self.word("AND") {
            left = Condition::And(Box::new(left), Box::new(self.factor()?));
        }
        Ok(left)
    }

    fn factor(&mut self) -> Result<Condition, String> {
        if self.word("NOT") {
            return Ok(Condition::Not(Box::new(self.factor()?)));
        }
        if self.sign("(") {
            let inner = self.condition()?;
            self.need(")")?;
            return Ok(inner);
        }
        let left = self.expr()?;
        if self.word("LIKE") {
            return Ok(Condition::Like(left, self.expr()?));
        }
        if self.word("NOT") {
            self.words(&["LIKE"])?;
            let like = Condition::Like(left, self.expr()?);
            return Ok(Condition::Not(Box::new(like)));
        }
        let relation = match self.tokens.get(self.at) {
            Some(Token::Sign("=")) => Relation::Equal,
            Some(Token::Sign("<>" | "!=")) => Relation::NotEqual,
            Some(Token::Sign("<")) => Relation::Less,
            Some(Token::Sign("<=")) => Relation::LessOrEqual,
            Some(Token::Sign(">")) => Relation::Greater,
            Some(Token::Sign(">=")) => Relation::GreaterOrEqual,
            _ => return self.wrong("a comparison"),
        };
        self.at += 1;
        Ok(Condition::Compare(relation, left, self.expr()?))
    }

    fn filter(&mut self) -> Result<Option<Condition>, String> {
        if self.word("WHERE") {
            self.condition().map(Some)
        } else {
            Ok(None)
        }
    }

    fn item(&mut self) -> Result<Item, String> {
        if self.is_word(0, "COUNT") && self.is_sign(1, "(") {
            let all = self.is_sign(2, "*") || self.is_word(2, "1");
            if !all || !self.is_sign(3, ")") {
                return Err("COUNT of anything but the rows".into());
            }
            self.at += 4;
            return Ok(Item::Count);
        }
        self.expr().map(Item::Of)
    }

    fn query(&mut self) -> Result<Query, String> {
        self.words(&["SELECT"])?;
        let items = self.list(Parser::item)?;
        self.words(&["FROM"])?;
        let table = self.name()?;
        let filter = self.filter()?;
        let mut order = Vec::new();
        if self.word("ORDER") {
            self.words(&["BY"])?;
            order = self.list(|p| {
                let column = p.name()?;
                let descending = p.word("DESC");
                if !descending {
                    p.word("ASC");
                }
                Ok((column, descending))
            })?;
        }
        let mut first = None;
        if self.word("FETCH") {
            self.words(&["FIRST"])?;
            first = Some(1);
            if let Some(Token::Word(n)) = self.tokens.get(self.at) {
                if let Ok(n) = n.parse() {
                    first = Some(n);
                    self.at += 1;
                }
            }
            if !(self.word("ROW") || self.word("ROWS")) {
                return self.wrong("ROW");
            }
            self.words(&["ONLY"])?;
        }
        Ok(Query {
            items,
            table,
            filter,
            order,
            first,
        })
    }

    fn statement(&mut self) -> Result<Statement, String> {
        if self.is_word(0, "SELECT") {
            return self.query().map(Statement::Select);
        }
        match self.name()?.as_str() {
            "INSERT" => {
                self.words(&["INTO"])?;
                let table = self.name()?;
                self.need("(")?;
                let columns = self.list(Parser::name)?;
                self.need(")")?;
                self.words(&["VALUES"])?;
                self.need("(")?;
                let values = self.list(Parser::expr)?;
                self.need(")")?;
                if values.len() != columns.len() {
                    return Err("INSERT values that are not one a column".into());
                }
                Ok(Statement::Insert {
                    table,
                    columns,
                    values,
                })
            }
            "UPDATE" => {
                let table = self.name()?;
                self.words(&["SET"])?;
                let sets = self.list(|p| {
                    let column = p.name()?;
                    p.need("=")?;
                    Ok((column, p.expr()?))
                })?;
                let filter = self.filter()?;
                Ok(Statement::Update {
                    table,
                    sets,
                    filter,
                })
            }
            "DELETE" => {
                self.words(&["FROM"])?;
                let table = self.name()?;
                let filter = self.filter()?;
                Ok(Statement::Delete { table, filter })
            }
            "OPEN" => {
                let cursor = self.name()?;
                self.words(&["FOR"])?;
                Ok(Statement::Open(cursor, self.query()?))
            }
            "FETCH" => self.name().map(Statement::Fetch),
            "CLOSE" => self.name().map(Statement::Close),
            "COMMIT" => Ok(Statement::Commit),
            "ROLLBACK" => Ok(Statement::Rollback),
            other => Err(format!("statement {other}")),
        }
    }
}

/// Parse one statement; `Err` says what the model does not take.
pub fn parse(text: &str) -> Result<Statement, String> {
    let mut p = Parser {
        tokens: tokens(text)?,
        at: 0,
        hosts: 0,
    };
    let statement = p.statement()?;
    if p.at < p.tokens.len() {
        return p.wrong("the end");
    }
    Ok(statement)
}
