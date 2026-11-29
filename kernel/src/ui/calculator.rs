//! Ind OS Core Calculator Engine & History (`SP-119+` / `SP-143`, `REQ-APP-CALC-001..003`)
//!
//! Pure `#![no_std]`, `#![forbid(unsafe_code)]`, zero-heap expression parser & evaluator:
//! - Standard arithmetic with operator precedence (`^` right-assoc, unary `+/-`, `*`/`/`, `+`/`-`, postfix `%`)
//! - Parentheses & implicit multiplication (`2(3+4)`, `(2+1)(3+2)`, `2pi`, `2sin(30)`)
//! - Scientific operations (`sin`, `cos`, `tan`, `ln`, `log`, `sqrt`, `^`, `pi`, `e`) in `DEG` or `RAD`
//! - Rolling 20-entry session history with 1-tap recall (`REQ-APP-CALC-003`)

#![forbid(unsafe_code)]

pub const CALC_EXPR_CAP: usize = 64;
pub const CALC_RESULT_CAP: usize = 32;
pub const CALC_HISTORY_CAP: usize = 20;

const PI: f64 = 3.14159265358979323846;
const FRAC_PI_2: f64 = 1.57079632679489661923;
const EULER_E: f64 = 2.71828182845904523536;
const LN_2: f64 = 0.69314718055994530942;
const LN_10: f64 = 2.30258509299404568402;
const SQRT_2: f64 = 1.41421356237309504880;
const HALF_SQRT_2: f64 = 0.70710678118654752440;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalcTab {
    Standard,
    Scientific,
    History,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalcError {
    Syntax,
    DivideByZero,
    Domain,
    Overflow,
    ExpressionTooLong,
}

impl CalcError {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Syntax => "Syntax error",
            Self::DivideByZero => "Cannot divide by 0",
            Self::Domain => "Domain error",
            Self::Overflow => "Overflow",
            Self::ExpressionTooLong => "Max 64 characters",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalcKey {
    Digit(u8),
    Dot,
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Percent,
    LeftParen,
    RightParen,
    SmartParen,
    Sin,
    Cos,
    Tan,
    Ln,
    Log10,
    Sqrt,
    Pi,
    E,
    Backspace,
    ClearAll,
    Equals,
    ToggleAngleMode,
    RecallHistory(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalcHistoryEntry {
    pub expr: [u8; CALC_EXPR_CAP],
    pub expr_len: u8,
    pub result: [u8; CALC_RESULT_CAP],
    pub result_len: u8,
    pub value_bits: u64,
}

impl CalcHistoryEntry {
    pub const fn empty() -> Self {
        Self {
            expr: [0; CALC_EXPR_CAP],
            expr_len: 0,
            result: [0; CALC_RESULT_CAP],
            result_len: 0,
            value_bits: 0,
        }
    }

    pub fn expr_str(&self) -> &str {
        core::str::from_utf8(&self.expr[..self.expr_len as usize]).unwrap_or("")
    }

    pub fn result_str(&self) -> &str {
        core::str::from_utf8(&self.result[..self.result_len as usize]).unwrap_or("")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalculatorState {
    pub tab: CalcTab,
    pub deg_mode: bool,
    pub expr: [u8; CALC_EXPR_CAP],
    pub expr_len: u8,
    pub preview: [u8; CALC_RESULT_CAP],
    pub preview_len: u8,
    pub last_answer_bits: u64,
    pub has_last_answer: bool,
    pub error: Option<CalcError>,
    pub just_evaluated: bool,
    pub history: [CalcHistoryEntry; CALC_HISTORY_CAP],
    pub history_count: u8,
}

impl CalculatorState {
    pub const fn new() -> Self {
        Self {
            tab: CalcTab::Standard,
            deg_mode: true,
            expr: [0; CALC_EXPR_CAP],
            expr_len: 0,
            preview: [b'0', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            preview_len: 1,
            last_answer_bits: 0,
            has_last_answer: false,
            error: None,
            just_evaluated: false,
            history: [CalcHistoryEntry::empty(); CALC_HISTORY_CAP],
            history_count: 0,
        }
    }

    pub fn expr_str(&self) -> &str {
        if self.expr_len == 0 {
            "0"
        } else {
            core::str::from_utf8(&self.expr[..self.expr_len as usize]).unwrap_or("0")
        }
    }

    pub fn preview_str(&self) -> &str {
        if self.preview_len == 0 {
            ""
        } else {
            core::str::from_utf8(&self.preview[..self.preview_len as usize]).unwrap_or("")
        }
    }

    pub fn clear_history(&mut self) {
        self.history = [CalcHistoryEntry::empty(); CALC_HISTORY_CAP];
        self.history_count = 0;
    }

    fn append_bytes(&mut self, bytes: &[u8]) -> Result<(), CalcError> {
        let len = self.expr_len as usize;
        if len + bytes.len() > CALC_EXPR_CAP {
            self.error = Some(CalcError::ExpressionTooLong);
            return Err(CalcError::ExpressionTooLong);
        }
        self.expr[len..len + bytes.len()].copy_from_slice(bytes);
        self.expr_len = (len + bytes.len()) as u8;
        self.error = None;
        Ok(())
    }

    fn clear_expr_keep_history(&mut self) {
        self.expr = [0; CALC_EXPR_CAP];
        self.expr_len = 0;
        self.preview = [0; CALC_RESULT_CAP];
        self.preview[0] = b'0';
        self.preview_len = 1;
        self.error = None;
        self.just_evaluated = false;
    }

    fn backspace_token(&mut self) {
        self.error = None;
        self.just_evaluated = false;
        let len = self.expr_len as usize;
        if len == 0 {
            return;
        }
        let s = &self.expr[..len];
        let suffixes: [&[u8]; 7] = [
            b"sqrt(",
            b"sin(",
            b"cos(",
            b"tan(",
            b"log(",
            b"ln(",
            b"pi",
        ];
        for suf in suffixes.iter() {
            if len >= suf.len() && &s[len - suf.len()..] == *suf {
                self.expr_len = (len - suf.len()) as u8;
                return;
            }
        }
        self.expr_len = (len - 1) as u8;
    }

    fn should_smart_close(&self) -> bool {
        let mut depth = 0i32;
        for &b in &self.expr[..self.expr_len as usize] {
            if b == b'(' {
                depth += 1;
            } else if b == b')' {
                depth -= 1;
            }
        }
        if depth <= 0 || self.expr_len == 0 {
            return false;
        }
        let last = self.expr[self.expr_len as usize - 1];
        last.is_ascii_digit() || last == b')' || last == b'%' || last == b'e' || last == b'i'
    }

    fn last_number_has_dot(&self) -> bool {
        let mut i = self.expr_len as usize;
        while i > 0 {
            i -= 1;
            let b = self.expr[i];
            if b == b'.' {
                return true;
            }
            if !b.is_ascii_digit() {
                break;
            }
        }
        false
    }

    fn seed_from_last_answer_if_evaluated(&mut self) {
        if self.just_evaluated && self.has_last_answer {
            let v = f64::from_bits(self.last_answer_bits);
            let mut buf = [0u8; CALC_RESULT_CAP];
            let formatted = format_calc_f64(v, &mut buf);
            self.expr = [0; CALC_EXPR_CAP];
            let cp = formatted.len().min(CALC_EXPR_CAP);
            self.expr[..cp].copy_from_slice(&formatted.as_bytes()[..cp]);
            self.expr_len = cp as u8;
            self.just_evaluated = false;
        }
    }

    fn update_preview(&mut self) {
        if self.expr_len == 0 {
            self.preview[0] = b'0';
            self.preview_len = 1;
            return;
        }
        // Build auto-closed temporary expression for live non-intrusive preview
        let mut tmp = [0u8; CALC_EXPR_CAP + 8];
        let len = self.expr_len as usize;
        tmp[..len].copy_from_slice(&self.expr[..len]);
        let mut depth = 0i32;
        for &b in &self.expr[..len] {
            if b == b'(' {
                depth += 1;
            } else if b == b')' {
                depth -= 1;
            }
        }
        let mut tlen = len;
        while depth > 0 && tlen < tmp.len() {
            tmp[tlen] = b')';
            tlen += 1;
            depth -= 1;
        }
        if let Ok(val) = evaluate_bytes(&tmp[..tlen], self.deg_mode) {
            let mut buf = [0u8; CALC_RESULT_CAP];
            let s = format_calc_f64(val, &mut buf);
            let n = s.len().min(CALC_RESULT_CAP);
            self.preview = [0; CALC_RESULT_CAP];
            self.preview[..n].copy_from_slice(&s.as_bytes()[..n]);
            self.preview_len = n as u8;
        }
    }

    fn push_history(&mut self, expr: &[u8], res: &[u8], val: f64) {
        // Shift newest entry to index 0 (`REQ-APP-CALC-003` rolling 20-calculation buffer).
        let mut i = CALC_HISTORY_CAP - 1;
        while i > 0 {
            self.history[i] = self.history[i - 1];
            i -= 1;
        }
        let mut entry = CalcHistoryEntry::empty();
        let el = expr.len().min(CALC_EXPR_CAP);
        entry.expr[..el].copy_from_slice(&expr[..el]);
        entry.expr_len = el as u8;
        let rl = res.len().min(CALC_RESULT_CAP);
        entry.result[..rl].copy_from_slice(&res[..rl]);
        entry.result_len = rl as u8;
        entry.value_bits = val.to_bits();
        self.history[0] = entry;
        if (self.history_count as usize) < CALC_HISTORY_CAP {
            self.history_count += 1;
        }
    }

    pub fn press(&mut self, key: CalcKey) {
        match key {
            CalcKey::ClearAll => {
                self.clear_expr_keep_history();
            }
            CalcKey::Backspace => {
                self.backspace_token();
                self.update_preview();
            }
            CalcKey::ToggleAngleMode => {
                self.deg_mode = !self.deg_mode;
                self.update_preview();
            }
            CalcKey::Digit(d) => {
                if self.just_evaluated {
                    self.clear_expr_keep_history();
                }
                let ch = b'0' + (d % 10);
                let _ = self.append_bytes(&[ch]);
                self.update_preview();
            }
            CalcKey::Dot => {
                if self.just_evaluated {
                    self.clear_expr_keep_history();
                }
                if self.expr_len == 0
                    || !self.expr[self.expr_len as usize - 1].is_ascii_digit()
                {
                    if self.last_number_has_dot() {
                        return;
                    }
                    let _ = self.append_bytes(b"0.");
                } else if !self.last_number_has_dot() {
                    let _ = self.append_bytes(b".");
                }
                self.update_preview();
            }
            CalcKey::Add | CalcKey::Sub | CalcKey::Mul | CalcKey::Div | CalcKey::Pow => {
                self.seed_from_last_answer_if_evaluated();
                let op = match key {
                    CalcKey::Add => b'+',
                    CalcKey::Sub => b'-',
                    CalcKey::Mul => b'*',
                    CalcKey::Div => b'/',
                    CalcKey::Pow => b'^',
                    _ => b'+',
                };
                if self.expr_len == 0 {
                    if op == b'-' {
                        let _ = self.append_bytes(b"-");
                    } else {
                        let _ = self.append_bytes(&[b'0', op]);
                    }
                } else {
                    let last = self.expr[self.expr_len as usize - 1];
                    if matches!(last, b'+' | b'-' | b'*' | b'/' | b'^') {
                        // Allow binary op + unary `-` (e.g. `2*-3`), otherwise replace binary op cleanly.
                        if op == b'-' && last != b'-' {
                            let _ = self.append_bytes(b"-");
                        } else if self.expr_len > 1
                            && matches!(
                                self.expr[self.expr_len as usize - 2],
                                b'+' | b'*' | b'/' | b'^' | b'('
                            )
                        {
                            // Keep unary sign cleanly if followed by another operator only when non-unary context
                            if last != op {
                                self.expr[self.expr_len as usize - 1] = op;
                            }
                        } else {
                            self.expr[self.expr_len as usize - 1] = op;
                        }
                    } else if last == b'(' && op != b'-' && op != b'+' {
                        return;
                    } else {
                        let _ = self.append_bytes(&[op]);
                    }
                }
                self.update_preview();
            }
            CalcKey::Percent => {
                self.seed_from_last_answer_if_evaluated();
                if self.expr_len > 0 {
                    let last = self.expr[self.expr_len as usize - 1];
                    if last.is_ascii_digit() || last == b')' || last == b'i' || last == b'e' || last == b'%' {
                        let _ = self.append_bytes(b"%");
                        self.update_preview();
                    }
                }
            }
            CalcKey::LeftParen => {
                if self.just_evaluated {
                    self.clear_expr_keep_history();
                }
                let _ = self.append_bytes(b"(");
                self.update_preview();
            }
            CalcKey::RightParen => {
                if self.should_smart_close() {
                    let _ = self.append_bytes(b")");
                    self.update_preview();
                }
            }
            CalcKey::SmartParen => {
                if self.just_evaluated {
                    self.clear_expr_keep_history();
                }
                if self.should_smart_close() {
                    let _ = self.append_bytes(b")");
                } else {
                    let _ = self.append_bytes(b"(");
                }
                self.update_preview();
            }
            CalcKey::Sin | CalcKey::Cos | CalcKey::Tan | CalcKey::Ln | CalcKey::Log10 | CalcKey::Sqrt => {
                if self.just_evaluated {
                    self.clear_expr_keep_history();
                }
                let tok: &[u8] = match key {
                    CalcKey::Sin => b"sin(",
                    CalcKey::Cos => b"cos(",
                    CalcKey::Tan => b"tan(",
                    CalcKey::Ln => b"ln(",
                    CalcKey::Log10 => b"log(",
                    CalcKey::Sqrt => b"sqrt(",
                    _ => b"",
                };
                let _ = self.append_bytes(tok);
                self.update_preview();
            }
            CalcKey::Pi => {
                if self.just_evaluated {
                    self.clear_expr_keep_history();
                }
                let _ = self.append_bytes(b"pi");
                self.update_preview();
            }
            CalcKey::E => {
                if self.just_evaluated {
                    self.clear_expr_keep_history();
                }
                let _ = self.append_bytes(b"e");
                self.update_preview();
            }
            CalcKey::Equals => {
                if self.expr_len == 0 {
                    self.preview[0] = b'0';
                    self.preview_len = 1;
                    self.error = None;
                    return;
                }
                match evaluate_bytes(&self.expr[..self.expr_len as usize], self.deg_mode) {
                    Ok(val) => {
                        let mut buf = [0u8; CALC_RESULT_CAP];
                        let res_s = format_calc_f64(val, &mut buf);
                        let res_b = res_s.as_bytes();
                        self.preview = [0; CALC_RESULT_CAP];
                        let n = res_b.len().min(CALC_RESULT_CAP);
                        self.preview[..n].copy_from_slice(&res_b[..n]);
                        self.preview_len = n as u8;
                        self.last_answer_bits = val.to_bits();
                        self.has_last_answer = true;
                        self.error = None;
                        self.just_evaluated = true;

                        let mut exp_copy = [0u8; CALC_EXPR_CAP];
                        let el = self.expr_len as usize;
                        exp_copy[..el].copy_from_slice(&self.expr[..el]);
                        self.push_history(&exp_copy[..el], &res_b[..n], val);
                    }
                    Err(e) => {
                        self.error = Some(e);
                        self.just_evaluated = false;
                    }
                }
            }
            CalcKey::RecallHistory(idx) => {
                if idx < self.history_count as usize {
                    let entry = self.history[idx];
                    self.expr = [0; CALC_EXPR_CAP];
                    let el = entry.expr_len as usize;
                    self.expr[..el].copy_from_slice(&entry.expr[..el]);
                    self.expr_len = entry.expr_len;
                    self.preview = entry.result;
                    self.preview_len = entry.result_len;
                    self.last_answer_bits = entry.value_bits;
                    self.has_last_answer = true;
                    self.error = None;
                    self.just_evaluated = false;
                    self.tab = CalcTab::Standard;
                }
            }
        }
    }
}

// =========================================================================
// Pure `#![no_std]` IEEE-754 Math Primitives (Zero Unsafe, Zero Heap)
// =========================================================================

#[inline]
fn abs_f64(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & 0x7FFF_FFFF_FFFF_FFFF)
}

#[inline]
fn trunc_f64(x: f64) -> f64 {
    let bits = x.to_bits();
    let sign = bits >> 63;
    let exp = ((bits >> 52) & 0x7FF) as i32 - 1023;
    if exp < 0 {
        return if sign != 0 { -0.0 } else { 0.0 };
    }
    if exp >= 52 {
        return x;
    }
    let frac_mask = (1u64 << (52 - exp)) - 1;
    f64::from_bits(bits & !frac_mask)
}

#[inline]
fn round_nearest_i64(x: f64) -> i64 {
    if x >= 0.0 {
        trunc_f64(x + 0.5) as i64
    } else {
        trunc_f64(x - 0.5) as i64
    }
}

pub fn sqrt_f64(x: f64) -> Result<f64, CalcError> {
    if x.is_nan() || x < 0.0 {
        return Err(CalcError::Domain);
    }
    if x == 0.0 {
        return Ok(0.0);
    }
    if x.is_infinite() {
        return Err(CalcError::Overflow);
    }
    let mut m = x;
    let mut exp2 = 0i32;
    while m >= 2.0 {
        m *= 0.25;
        exp2 += 1;
    }
    while m < 0.5 {
        m *= 4.0;
        exp2 -= 1;
    }
    let mut y = 0.5 * (1.0 + m);
    for _ in 0..8 {
        y = 0.5 * (y + m / y);
    }
    while exp2 > 0 {
        y *= 2.0;
        exp2 -= 1;
    }
    while exp2 < 0 {
        y *= 0.5;
        exp2 += 1;
    }
    Ok(y)
}

/// Computes `sin(r)` and `cos(r)` via Taylor series on reduced `|r| <= PI/4`.
#[inline]
fn sin_cos_kernel(r: f64) -> (f64, f64) {
    let r2 = r * r;
    // Degree-17 minimax/Taylor over |r| <= 0.7854 yields ~1e-16 accuracy
    let s = r
        * (1.0
            - r2 / 6.0
                * (1.0
                    - r2 / 20.0
                        * (1.0
                            - r2 / 42.0
                                * (1.0
                                    - r2 / 72.0
                                        * (1.0 - r2 / 110.0 * (1.0 - r2 / 156.0 * (1.0 - r2 / 210.0)))))));
    let c = 1.0
        - r2 / 2.0
            * (1.0
                - r2 / 12.0
                    * (1.0
                        - r2 / 30.0
                            * (1.0
                                - r2 / 56.0
                                    * (1.0 - r2 / 90.0 * (1.0 - r2 / 132.0 * (1.0 - r2 / 182.0))))));
    (s, c)
}

fn sin_cos_f64(x: f64, deg_mode: bool) -> Result<(f64, f64), CalcError> {
    if !x.is_finite() {
        return Err(CalcError::Domain);
    }
    let (quad, r) = if deg_mode {
        if abs_f64(x) > 1e12 {
            return Err(CalcError::Domain);
        }
        // Reduce degrees before converting to radians so cardinal angles stay exact
        let mut d = x - trunc_f64(x / 360.0) * 360.0;
        if d < 0.0 {
            d += 360.0;
        }
        let k = round_nearest_i64(d / 90.0);
        let rem_deg = d - (k as f64) * 90.0;
        ((k.rem_euclid(4)) as u8, rem_deg * (PI / 180.0))
    } else {
        if abs_f64(x) > 1e9 {
            return Err(CalcError::Domain);
        }
        let k = round_nearest_i64(x / FRAC_PI_2);
        let r = x - (k as f64) * FRAC_PI_2;
        ((k.rem_euclid(4)) as u8, r)
    };
    let (s, c) = sin_cos_kernel(r);
    let out = match quad {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    };
    Ok(out)
}

pub fn sin_f64(x: f64, deg_mode: bool) -> Result<f64, CalcError> {
    Ok(sin_cos_f64(x, deg_mode)?.0)
}

pub fn cos_f64(x: f64, deg_mode: bool) -> Result<f64, CalcError> {
    Ok(sin_cos_f64(x, deg_mode)?.1)
}

pub fn tan_f64(x: f64, deg_mode: bool) -> Result<f64, CalcError> {
    let (s, c) = sin_cos_f64(x, deg_mode)?;
    if abs_f64(c) < 1e-13 {
        return Err(CalcError::Domain);
    }
    Ok(s / c)
}

pub fn exp_f64(x: f64) -> Result<f64, CalcError> {
    if x.is_nan() {
        return Err(CalcError::Domain);
    }
    if x > 709.78 {
        return Err(CalcError::Overflow);
    }
    if x < -745.0 {
        return Ok(0.0);
    }
    let k = round_nearest_i64(x / LN_2);
    let r = x - (k as f64) * LN_2;
    let mut sum = 1.0;
    let mut term = 1.0;
    let mut n = 1;
    while n <= 22 {
        term *= r / (n as f64);
        sum += term;
        if abs_f64(term) < 1e-17 {
            break;
        }
        n += 1;
    }
    let mut out = sum;
    let mut rem = k;
    while rem >= 64 {
        out *= 18446744073709551616.0; // 2^64
        rem -= 64;
    }
    while rem > 0 {
        out *= 2.0;
        rem -= 1;
    }
    while rem <= -64 {
        out *= 5.421010862427522e-20; // 2^-64
        rem += 64;
    }
    while rem < 0 {
        out *= 0.5;
        rem += 1;
    }
    if !out.is_finite() {
        return Err(CalcError::Overflow);
    }
    Ok(out)
}

pub fn ln_f64(x: f64) -> Result<f64, CalcError> {
    if !x.is_finite() || x <= 0.0 {
        return Err(CalcError::Domain);
    }
    let mut m = x;
    let mut exp2 = 0i32;
    while m > SQRT_2 {
        m *= 0.5;
        exp2 += 1;
    }
    while m < HALF_SQRT_2 {
        m *= 2.0;
        exp2 -= 1;
    }
    let u = (m - 1.0) / (m + 1.0);
    let u2 = u * u;
    let mut pow_u = u;
    let mut sum = 0.0;
    let mut denom = 1.0;
    for _ in 0..14 {
        sum += pow_u / denom;
        pow_u *= u2;
        denom += 2.0;
    }
    Ok(2.0 * sum + (exp2 as f64) * LN_2)
}

pub fn log10_f64(x: f64) -> Result<f64, CalcError> {
    Ok(ln_f64(x)? / LN_10)
}

pub fn pow_f64(base: f64, exp: f64) -> Result<f64, CalcError> {
    if !base.is_finite() || !exp.is_finite() {
        return Err(CalcError::Domain);
    }
    // Fast exact integer power path supports negative bases cleanly (`(-2)^3 = -8`).
    if abs_f64(exp) <= 1_000_000.0 && exp == trunc_f64(exp) {
        let mut n = exp as i64;
        if n == 0 {
            return Ok(1.0);
        }
        let inv = n < 0;
        let mut un = if inv { -n } else { n } as u64;
        let mut acc = 1.0;
        let mut cur = base;
        while un > 0 {
            if (un & 1) != 0 {
                acc *= cur;
            }
            un >>= 1;
            if un > 0 {
                cur *= cur;
            }
        }
        let res = if inv {
            if acc == 0.0 {
                return Err(CalcError::DivideByZero);
            }
            1.0 / acc
        } else {
            acc
        };
        let _ = &mut n;
        if !res.is_finite() {
            return Err(CalcError::Overflow);
        }
        return Ok(res);
    }
    if base == 0.0 {
        return if exp > 0.0 { Ok(0.0) } else { Err(CalcError::Domain) };
    }
    if base < 0.0 {
        return Err(CalcError::Domain);
    }
    exp_f64(exp * ln_f64(base)?)
}

// =========================================================================
// Clean 12-Significant-Digit `#![no_std]` Float Formatter
// =========================================================================

pub fn format_calc_f64<'a>(raw: f64, buf: &'a mut [u8; CALC_RESULT_CAP]) -> &'a str {
    if !raw.is_finite() {
        let msg = b"Error";
        buf[..msg.len()].copy_from_slice(msg);
        return core::str::from_utf8(&buf[..msg.len()]).unwrap_or("Error");
    }
    let val = if abs_f64(raw) < 1e-12 { 0.0 } else { raw };
    let mut pos = 0usize;
    if val == 0.0 {
        buf[0] = b'0';
        return "0";
    }
    let neg = val < 0.0;
    let mut mag = abs_f64(val);
    if neg {
        buf[pos] = b'-';
        pos += 1;
    }

    // Scale `mag` to `[10^11, 10^12)` so 12 significant digits round cleanly without `std`.
    let mut e10: i32 = 11;
    while mag >= 1e12 {
        mag /= 10.0;
        e10 += 1;
    }
    while mag < 1e11 {
        mag *= 10.0;
        e10 -= 1;
    }
    let mut rounded = trunc_f64(mag + 0.5) as u64;
    if rounded >= 1_000_000_000_000 {
        rounded /= 10;
        e10 += 1;
    }

    let mut digits = [0u8; 12];
    let mut tmp = rounded;
    let mut idx = 12;
    while idx > 0 {
        idx -= 1;
        digits[idx] = b'0' + (tmp % 10) as u8;
        tmp /= 10;
    }

    // Strip trailing significant zeros to determine actual significant digit length `sig`.
    let mut sig = 12usize;
    while sig > 1 && digits[sig - 1] == b'0' {
        sig -= 1;
    }

    if e10 >= -4 && e10 < 12 {
        let int_digits = e10 + 1;
        if int_digits <= 0 {
            buf[pos] = b'0';
            buf[pos + 1] = b'.';
            pos += 2;
            let zeros = (-int_digits) as usize;
            for _ in 0..zeros {
                if pos < CALC_RESULT_CAP {
                    buf[pos] = b'0';
                    pos += 1;
                }
            }
            for &d in &digits[..sig] {
                if pos < CALC_RESULT_CAP {
                    buf[pos] = d;
                    pos += 1;
                }
            }
        } else if (int_digits as usize) >= sig {
            for i in 0..(int_digits as usize) {
                if pos < CALC_RESULT_CAP {
                    buf[pos] = if i < sig { digits[i] } else { b'0' };
                    pos += 1;
                }
            }
        } else {
            let cut = int_digits as usize;
            for &d in &digits[..cut] {
                if pos < CALC_RESULT_CAP {
                    buf[pos] = d;
                    pos += 1;
                }
            }
            if pos < CALC_RESULT_CAP {
                buf[pos] = b'.';
                pos += 1;
            }
            for &d in &digits[cut..sig] {
                if pos < CALC_RESULT_CAP {
                    buf[pos] = d;
                    pos += 1;
                }
            }
        }
    } else {
        buf[pos] = digits[0];
        pos += 1;
        if sig > 1 && pos < CALC_RESULT_CAP {
            buf[pos] = b'.';
            pos += 1;
            for &d in &digits[1..sig] {
                if pos < CALC_RESULT_CAP {
                    buf[pos] = d;
                    pos += 1;
                }
            }
        }
        if pos < CALC_RESULT_CAP {
            buf[pos] = b'E';
            pos += 1;
        }
        let mut ae = if e10 < 0 {
            if pos < CALC_RESULT_CAP {
                buf[pos] = b'-';
                pos += 1;
            }
            (-e10) as u32
        } else {
            e10 as u32
        };
        let mut ebuf = [0u8; 6];
        let mut ep = 0usize;
        if ae == 0 {
            ebuf[0] = b'0';
            ep = 1;
        } else {
            while ae > 0 {
                ebuf[ep] = b'0' + (ae % 10) as u8;
                ae /= 10;
                ep += 1;
            }
        }
        while ep > 0 && pos < CALC_RESULT_CAP {
            ep -= 1;
            buf[pos] = ebuf[ep];
            pos += 1;
        }
    }
    core::str::from_utf8(&buf[..pos]).unwrap_or("Error")
}

// =========================================================================
// Recursive-Descent Arithmetic & Scientific Expression Evaluator
// =========================================================================

struct Parser<'a> {
    src: &'a [u8],
    pos: usize,
    deg_mode: bool,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.src.get(self.pos).copied()
    }

    fn starts_with(&self, pat: &[u8]) -> bool {
        self.src[self.pos..].starts_with(pat)
    }

    fn parse_expr(&mut self) -> Result<f64, CalcError> {
        let mut acc = self.parse_term()?;
        while let Some(op) = self.peek() {
            if op == b'+' {
                self.pos += 1;
                acc += self.parse_term()?;
            } else if op == b'-' {
                self.pos += 1;
                acc -= self.parse_term()?;
            } else {
                break;
            }
            if !acc.is_finite() {
                return Err(CalcError::Overflow);
            }
        }
        Ok(acc)
    }

    fn starts_implicit_factor(&self) -> bool {
        let Some(b) = self.peek() else {
            return false;
        };
        b == b'('
            || b.is_ascii_digit()
            || self.starts_with(b"pi")
            || self.starts_with(b"sin(")
            || self.starts_with(b"cos(")
            || self.starts_with(b"tan(")
            || self.starts_with(b"ln(")
            || self.starts_with(b"log(")
            || self.starts_with(b"sqrt(")
            || b == b'e'
    }

    fn parse_term(&mut self) -> Result<f64, CalcError> {
        let mut acc = self.parse_power()?;
        loop {
            match self.peek() {
                Some(b'*') => {
                    self.pos += 1;
                    acc *= self.parse_power()?;
                }
                Some(b'/') => {
                    self.pos += 1;
                    let rhs = self.parse_power()?;
                    if rhs == 0.0 {
                        return Err(CalcError::DivideByZero);
                    }
                    acc /= rhs;
                }
                _ if self.starts_implicit_factor() => {
                    acc *= self.parse_power()?;
                }
                _ => break,
            }
            if !acc.is_finite() {
                return Err(CalcError::Overflow);
            }
        }
        Ok(acc)
    }

    fn parse_power(&mut self) -> Result<f64, CalcError> {
        let base = self.parse_unary()?;
        if self.peek() == Some(b'^') {
            self.pos += 1;
            let exp = self.parse_power()?;
            pow_f64(base, exp)
        } else {
            Ok(base)
        }
    }

    fn parse_unary(&mut self) -> Result<f64, CalcError> {
        match self.peek() {
            Some(b'+') => {
                self.pos += 1;
                self.parse_unary()
            }
            Some(b'-') => {
                self.pos += 1;
                // Keep `-2^2 = -(2^2) = -4` standard mathematical precedence
                Ok(-self.parse_power()?)
            }
            _ => self.parse_postfix(),
        }
    }

    fn parse_postfix(&mut self) -> Result<f64, CalcError> {
        let mut val = self.parse_primary()?;
        while self.peek() == Some(b'%') {
            self.pos += 1;
            val /= 100.0;
        }
        Ok(val)
    }

    fn parse_primary(&mut self) -> Result<f64, CalcError> {
        if self.pos >= self.src.len() {
            return Err(CalcError::Syntax);
        }
        if self.starts_with(b"sqrt(") {
            self.pos += 5;
            let inner = self.parse_expr()?;
            if self.peek() != Some(b')') {
                return Err(CalcError::Syntax);
            }
            self.pos += 1;
            return sqrt_f64(inner);
        }
        if self.starts_with(b"sin(") {
            self.pos += 4;
            let inner = self.parse_expr()?;
            if self.peek() != Some(b')') {
                return Err(CalcError::Syntax);
            }
            self.pos += 1;
            return sin_f64(inner, self.deg_mode);
        }
        if self.starts_with(b"cos(") {
            self.pos += 4;
            let inner = self.parse_expr()?;
            if self.peek() != Some(b')') {
                return Err(CalcError::Syntax);
            }
            self.pos += 1;
            return cos_f64(inner, self.deg_mode);
        }
        if self.starts_with(b"tan(") {
            self.pos += 4;
            let inner = self.parse_expr()?;
            if self.peek() != Some(b')') {
                return Err(CalcError::Syntax);
            }
            self.pos += 1;
            return tan_f64(inner, self.deg_mode);
        }
        if self.starts_with(b"ln(") {
            self.pos += 3;
            let inner = self.parse_expr()?;
            if self.peek() != Some(b')') {
                return Err(CalcError::Syntax);
            }
            self.pos += 1;
            return ln_f64(inner);
        }
        if self.starts_with(b"log(") {
            self.pos += 4;
            let inner = self.parse_expr()?;
            if self.peek() != Some(b')') {
                return Err(CalcError::Syntax);
            }
            self.pos += 1;
            return log10_f64(inner);
        }
        if self.starts_with(b"pi") {
            self.pos += 2;
            return Ok(PI);
        }
        if self.peek() == Some(b'e') {
            self.pos += 1;
            return Ok(EULER_E);
        }
        if self.peek() == Some(b'(') {
            self.pos += 1;
            let inner = self.parse_expr()?;
            if self.peek() != Some(b')') {
                return Err(CalcError::Syntax);
            }
            self.pos += 1;
            return Ok(inner);
        }
        self.parse_number()
    }

    fn parse_number(&mut self) -> Result<f64, CalcError> {
        let start = self.pos;
        let mut int_part = 0.0f64;
        let mut frac_part = 0.0f64;
        let mut frac_scale = 0.1f64;
        let mut digits_seen = false;

        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                digits_seen = true;
                int_part = int_part * 10.0 + ((b - b'0') as f64);
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while let Some(b) = self.peek() {
                if b.is_ascii_digit() {
                    digits_seen = true;
                    frac_part += ((b - b'0') as f64) * frac_scale;
                    frac_scale *= 0.1;
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }
        if !digits_seen || self.pos == start {
            return Err(CalcError::Syntax);
        }
        let mut val = int_part + frac_part;
        // Support recalled uppercase scientific notation like `1.5E-10` without conflicting with `e` constant
        if self.peek() == Some(b'E') {
            self.pos += 1;
            let mut neg_exp = false;
            if self.peek() == Some(b'-') {
                neg_exp = true;
                self.pos += 1;
            } else if self.peek() == Some(b'+') {
                self.pos += 1;
            }
            let mut exp_digits = 0i32;
            let mut has_exp = false;
            while let Some(b) = self.peek() {
                if b.is_ascii_digit() {
                    has_exp = true;
                    exp_digits = exp_digits.saturating_mul(10).saturating_add((b - b'0') as i32);
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if !has_exp {
                return Err(CalcError::Syntax);
            }
            let e_signed = if neg_exp { -exp_digits } else { exp_digits };
            let scale = pow_f64(10.0, e_signed as f64)?;
            val *= scale;
        }
        if !val.is_finite() {
            return Err(CalcError::Overflow);
        }
        Ok(val)
    }
}

pub fn evaluate_bytes(expr: &[u8], deg_mode: bool) -> Result<f64, CalcError> {
    if expr.is_empty() {
        return Err(CalcError::Syntax);
    }
    let mut p = Parser {
        src: expr,
        pos: 0,
        deg_mode,
    };
    let val = p.parse_expr()?;
    if p.pos != p.src.len() {
        return Err(CalcError::Syntax);
    }
    if !val.is_finite() {
        return Err(CalcError::Overflow);
    }
    Ok(val)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64, eps: f64) {
        assert!(abs_f64(a - b) <= eps, "expected {a} ~ {b} (eps={eps})");
    }

    #[test]
    fn precedence_parentheses_and_implicit_mul() {
        approx(evaluate_bytes(b"2+3*4", true).unwrap(), 14.0, 1e-12);
        approx(evaluate_bytes(b"(2+3)*4", true).unwrap(), 20.0, 1e-12);
        approx(evaluate_bytes(b"2(3+4)", true).unwrap(), 14.0, 1e-12);
        approx(evaluate_bytes(b"2^3^2", true).unwrap(), 512.0, 1e-12);
        approx(evaluate_bytes(b"-2^2", true).unwrap(), -4.0, 1e-12);
        approx(evaluate_bytes(b"(-2)^2", true).unwrap(), 4.0, 1e-12);
        approx(evaluate_bytes(b"200*15%", true).unwrap(), 30.0, 1e-12);
    }

    #[test]
    fn scientific_deg_rad_log_exp_and_formatting() {
        approx(evaluate_bytes(b"sin(30)", true).unwrap(), 0.5, 1e-12);
        approx(evaluate_bytes(b"cos(60)", true).unwrap(), 0.5, 1e-12);
        approx(evaluate_bytes(b"tan(45)", true).unwrap(), 1.0, 1e-12);
        approx(evaluate_bytes(b"sin(pi/2)", false).unwrap(), 1.0, 1e-12);
        approx(evaluate_bytes(b"sqrt(144)+log(1000)+ln(e^4)", true).unwrap(), 19.0, 1e-12);

        let mut b = [0u8; CALC_RESULT_CAP];
        assert_eq!(format_calc_f64(0.1 + 0.2, &mut b), "0.3");
        assert_eq!(format_calc_f64(evaluate_bytes(b"sin(30)", true).unwrap(), &mut b), "0.5");
        assert_eq!(format_calc_f64(evaluate_bytes(b"tan(45)", true).unwrap(), &mut b), "1");
    }

    #[test]
    fn error_states_and_history_recall_state_machine() {
        assert_eq!(evaluate_bytes(b"5/0", true), Err(CalcError::DivideByZero));
        assert_eq!(evaluate_bytes(b"tan(90)", true), Err(CalcError::Domain));
        assert_eq!(evaluate_bytes(b"ln(-1)", true), Err(CalcError::Domain));
        assert_eq!(evaluate_bytes(b"sqrt(-9)", true), Err(CalcError::Domain));
        assert_eq!(evaluate_bytes(b"(1+2", true), Err(CalcError::Syntax));

        let mut calc = CalculatorState::new();
        for ch in [
            CalcKey::Digit(1),
            CalcKey::Digit(2),
            CalcKey::Add,
            CalcKey::Digit(3),
            CalcKey::Mul,
            CalcKey::SmartParen,
            CalcKey::Digit(4),
            CalcKey::Add,
            CalcKey::Digit(5),
            CalcKey::SmartParen,
            CalcKey::Equals,
        ] {
            calc.press(ch);
        }
        assert_eq!(calc.expr_str(), "12+3*(4+5)");
        assert_eq!(calc.preview_str(), "39");
        assert_eq!(calc.history_count, 1);

        // Operator right after Equals continues chaining from last answer (`39+1=40`)
        calc.press(CalcKey::Add);
        calc.press(CalcKey::Digit(1));
        calc.press(CalcKey::Equals);
        assert_eq!(calc.preview_str(), "40");
        assert_eq!(calc.history_count, 2);

        // Verify rolling 20-entry cap & recall (`REQ-APP-CALC-003`)
        for n in 1..=22u8 {
            calc.press(CalcKey::ClearAll);
            calc.press(CalcKey::Digit(n % 10));
            calc.press(CalcKey::Add);
            calc.press(CalcKey::Digit(1));
            calc.press(CalcKey::Equals);
        }
        assert_eq!(calc.history_count as usize, CALC_HISTORY_CAP);
        calc.press(CalcKey::RecallHistory(0));
        assert_eq!(calc.tab, CalcTab::Standard);
        assert_eq!(calc.expr_str(), "2+1");
        assert_eq!(calc.preview_str(), "3");
    }
}
