//! The symbols MathNote knows, and how each is written in LaTeX.

/// A symbol's place in [`SYMBOLS`]. The models use the same numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Name(pub u8);

/// MathNote's name for each symbol, and its LaTeX.
#[rustfmt::skip]
pub const SYMBOLS: [(&str, &str); 128] = [
    ("<pad>", ""), ("<unk>", ""), ("!", "!"), ("(", "("), (")", ")"), ("+", "+"), (",", ","), ("-", "-"),
    ("0", "0"), ("1", "1"), ("2", "2"), ("3", "3"), ("4", "4"), ("5", "5"), ("6", "6"), ("7", "7"),
    ("8", "8"), ("9", "9"), (";", ";"), ("<", "<"), ("=", "="), (">", ">"), ("A_cap", "A"), ("B_cap", "B"),
    ("C_cap", "C"), ("D_cap", "D"), ("Delta_cap", r"\Delta"), ("E_cap", "E"), ("F_cap", "F"),
    ("G_cap", "G"), ("Gamma_cap", r"\Gamma"), ("H_cap", "H"), ("I_cap", "I"), ("J_cap", "J"),
    ("K_cap", "K"), ("L_cap", "L"), ("M_cap", "M"), ("N_cap", "N"), ("O_cap", "O"), ("Omega_up", r"\Omega"),
    ("P_cap", "P"), ("Phi_up", r"\Phi"), ("Pi_up", r"\Pi"), ("Psi_up", r"\Psi"), ("Q_cap", "Q"),
    ("R_cap", "R"), ("S_cap", "S"), ("Sigma_up", r"\Sigma"), ("T_cap", "T"), ("U_cap", "U"), ("V_cap", "V"),
    ("W_cap", "W"), ("X_cap", "X"), ("Y_cap", "Y"), ("Z_cap", "Z"), ("[", "["), ("]", "]"), ("a", "a"),
    ("alpha", r"\alpha"), ("b", "b"), ("beta", r"\beta"), ("c", "c"), ("cap", r"\cap"), ("cdot", r"\cdot"),
    ("colon", ":"), ("cup", r"\cup"), ("d", "d"), ("delta", r"\delta"), ("div", r"\div"), ("dot", "."),
    ("e", "e"), ("epsilon", r"\epsilon"), ("exists", r"\exists"), ("expression", ""), ("f", "f"),
    ("forall", r"\forall"), ("frac_bar", "-"), ("g", "g"), ("gamma", r"\gamma"), ("geq", r"\geq"),
    ("h", "h"), ("i", "i"), ("in", r"\in"), ("infty", r"\infty"), ("int", r"\int"), ("j", "j"), ("k", "k"),
    ("l", "l"), ("lambda", r"\lambda"), ("lbrace", r"\lbrace"), ("ldots", r"\ldots"),
    ("leftarrow", r"\leftarrow"), ("leq", r"\leq"), ("m", "m"), ("mu", r"\mu"), ("n", "n"),
    ("nabla", r"\nabla"), ("neq", r"\neq"), ("o", "o"), ("omega", r"\omega"), ("p", "p"),
    ("partial", r"\partial"), ("phi", r"\phi"), ("pi", r"\pi"), ("pm", r"\pm"), ("prime", r"\prime"),
    ("prod", r"\prod"), ("psi", r"\psi"), ("q", "q"), ("r", "r"), ("rbrace", r"\rbrace"),
    ("rightarrow", r"\rightarrow"), ("s", "s"), ("sigma", r"\sigma"), ("slash", "/"), ("sqrt", r"\sqrt"),
    ("subset", r"\subset"), ("sum", r"\sum"), ("t", "t"), ("theta", r"\theta"), ("times", r"\times"),
    ("u", "u"), ("v", "v"), ("w", "w"), ("x", "x"), ("y", "y"), ("z", "z"), ("|", "|"),
];

pub fn find(name: &str) -> Option<Name> {
    SYMBOLS.iter().position(|(n, _)| *n == name).map(|i| Name(i as u8))
}

impl Name {
    pub fn text(self) -> &'static str {
        SYMBOLS[self.0 as usize].0
    }

    pub fn latex(self) -> &'static str {
        SYMBOLS[self.0 as usize].1
    }

    pub fn is(self, name: &str) -> bool {
        self.text() == name
    }

    pub fn is_one_of(self, names: &[&str]) -> bool {
        names.contains(&self.text())
    }
}
