//! Turns English text into speech sounds, using letter-to-sound rules in the
//! style of the 1976 US Naval Research Laboratory set.

/// Rule: (letters before, letters to read, letters after, sounds)
/// Pattern marks: `#` one or more vowels, `:` zero or more consonants, `^` one
/// consonant, `.` a voiced consonant, `+` e/i/y, `%` a word ending such as -ing,
/// `&` a hissing sound, `@` a sound that turns long U into OO, ` ` word edge.
type Rule = (&'static str, &'static str, &'static str, &'static str);

#[rustfmt::skip]
static RULES: &[(char, &[Rule])] = &[
('A', &[("","A"," ","AX"),(" ","ARE"," ","AA R"),(" ","AR","O","AX R"),("","AR","#","EH R"),("^","AS","#","EY S"),
 ("","A","WA","AX"),("","AW","","AO"),(" :","ANY","","EH N IY"),("","A","^+#","EY"),("#:","ALLY","","AX L IY"),
 (" ","AL","#","AX L"),("","AGAIN","","AX G EH N"),("#:","AG","E","IH JH"),("","A","^+:#","AE"),(" :","A","^+ ","EY"),
 ("","A","^%","EY"),(" ","ARR","","AX R"),("","ARR","","AE R"),(" :","AR"," ","AA R"),("","AR"," ","ER"),("","AR","","AA R"),
 ("","AIR","","EH R"),("","AI","","EY"),("","AY","","EY"),("","AU","","AO"),("#:","AL"," ","AX L"),("#:","ALS"," ","AX L Z"),
 ("","ALK","","AO K"),("","AL","^","AO L"),(" :","ABLE","","EY B AX L"),("","ABLE","","AX B AX L"),("","ANG","+","EY N JH"),("","A","","AE")]),
('B', &[(" ","BE","^#","B IH"),("","BEING","","B IY IH NX"),(" ","BOTH"," ","B OW TH"),(" ","BUS","#","B IH Z"),("","BUIL","","B IH L"),("","BB","","B"),("","B"," ",""),("","B","","B")]),
('C', &[(" ","CH","^","K"),("^E","CH","","K"),("","CH","","CH"),(" S","CI","#","S AY"),("","CI","A","SH"),("","CI","O","SH"),("","CI","EN","SH"),
 ("","CC","+","K S"),("","CC","","K"),("","C","+","S"),("","CK","","K"),("","COM","%","K AH M"),("","C","","K")]),
('D', &[("#:","DED"," ","D IH D"),(".E","D"," ","D"),("#:^E","D"," ","T"),(" ","DE","^#","D IH"),(" ","DO"," ","D UW"),(" ","DOES","","D AH Z"),
 (" ","DOING","","D UW IH NX"),(" ","DOW","","D AW"),("","DD","","D"),("","DU","A","JH UW"),("","DGE","","JH"),("","D","","D")]),
('E', &[("#:","E"," ",""),("'^:","E"," ",""),(" :","E"," ","IY"),("#","ED"," ","D"),("#:","E","D ",""),("","EV","ER","EH V"),("","E","^%","IY"),
 ("","ERI","#","IY R IY"),("","ERI","","EH R IH"),("#:","ER","#","ER"),("","ER","#","EH R"),("","ER","","ER"),(" ","EVEN","","IY V EH N"),
 ("#:","E","W",""),("@","EW","","UW"),("","EW","","Y UW"),("","E","O","IY"),("#:&","ES"," ","IH Z"),("#:","E","S ",""),("#:","ELY"," ","L IY"),
 ("#:","EMENT","","M EH N T"),("","EFUL","","F UH L"),("","EE","","IY"),("","EARN","","ER N"),(" ","EAR","^","ER"),("","EAD","","EH D"),
 ("#:","EA"," ","IY AX"),("","EA","SU","EH"),("","EA","","IY"),("","EIGH","","EY"),("","EI","","IY"),(" ","EYE","","AY"),("","EY","","IY"),
 ("","EU","","Y UW"),("","E","","EH")]),
('F', &[("","FUL","","F UH L"),("","FF","","F"),("","F","","F")]),
('G', &[("","GIV","","G IH V"),(" ","G","I^","G"),("","GE","T","G EH"),("SU","GGES","","G JH EH S"),("","GG","","G"),(" B#","G","","G"),
 ("","G","+","JH"),("","GREAT","","G R EY T"),(" ","GN","","N"),("#","GH","",""),("","G","","G")]),
('H', &[(" ","HAV","","HH AE V"),(" ","HERE","","HH IY R"),(" ","HOUR","","AW ER"),("","HOW","","HH AW"),("","H","#","HH"),("","H","","")]),
('I', &[(" ","IN","","IH N"),(" ","I"," ","AY"),("","IN","D","AY N"),("","IER","","IY ER"),("#:R","IED","","IY D"),("","IED"," ","AY D"),("","IEN","","IY EH N"),
 ("","IE","T","AY EH"),(" :","I","%","AY"),("","I","%","IY"),("","IE","","IY"),("","I","^+:#","IH"),("","IR","#","AY R"),("","IZ","%","AY Z"),
 ("","IS","%","AY Z"),("","I","D%","AY"),("+^","I","^+","IH"),("","I","T%","AY"),("#:^","I","^+","IH"),("","I","^+","AY"),("","IR","","ER"),
 ("","IGH","","AY"),("","ILD","","AY L D"),("","IGN"," ","AY N"),("","IGN","^","AY N"),("","IGN","%","AY N"),("","IQUE","","IY K"),("","I","","IH")]),
('J', &[("","J","","JH")]),
('K', &[(" ","K","N",""),("","K","","K")]),
('L', &[("","LO","C#","L OW"),("L","L","",""),("#:^","L","%","AX L"),("","LEAD","","L IY D"),("","L","","L")]),
('M', &[("","MOV","","M UW V"),("","MM","","M"),("","M","","M")]),
('N', &[("E","NG","+","N JH"),("","NG","R","NX G"),("","NG","#","NX G"),("","NGL","%","NX G AX L"),("","NG","","NX"),("","NK","","NX K"),(" ","NOW"," ","N AW"),("","NN","","N"),("","N","","N")]),
('O', &[("","OF"," ","AX V"),("","OROUGH","","ER OW"),("#:","OR"," ","ER"),("#:","ORS"," ","ER Z"),("","OR","","AO R"),(" ","ONE","","W AH N"),("","OW","","OW"),
 (" ","OVER","","OW V ER"),("","OV","","AH V"),("","O","^%","OW"),("","O","^EN","OW"),("","O","^I#","OW"),("","OL","D","OW L"),("","OUGHT","","AO T"),
 ("","OUGH","","AH F"),(" ","OU","","AW"),("H","OU","S#","AW"),("","OUS","","AX S"),("","OUR","","AO R"),("","OULD","","UH D"),("^","OU","^L","AH"),
 ("","OUP","","UW P"),("","OU","","AW"),("","OY","","OY"),("","OING","","OW IH NX"),("","OI","","OY"),("","OOR","","AO R"),("","OOK","","UH K"),
 ("","OOD","","UH D"),("","OO","","UW"),("","O","E","OW"),("","O"," ","OW"),("","OA","","OW"),(" ","ONLY","","OW N L IY"),(" ","ONCE","","W AH N S"),
 ("C","O","N","AA"),("","O","NG","AO"),(" :^","O","N","AH"),("I","ON","","AX N"),("#:","ON"," ","AX N"),("#^","ON","","AX N"),("","O","ST ","OW"),
 ("","OF","^","AO F"),("","OTHER","","AH DH ER"),("","OSS"," ","AO S"),("#:^","OM","","AH M"),("","O","","AA")]),
('P', &[("","PH","","F"),("","PEOP","","P IY P"),("","POW","","P AW"),("","PUT"," ","P UH T"),("","PP","","P"),("","P","","P")]),
('Q', &[("","QUAR","","K W AO R"),("","QU","","K W"),("","Q","","K")]),
('R', &[(" ","RE","^#","R IY"),("","RR","","R"),("","R","","R")]),
('S', &[("","SH","","SH"),("#","SION","","ZH AX N"),("","SOME","","S AH M"),("#","SUR","#","ZH ER"),("","SUR","#","SH ER"),("#","SU","#","ZH UW"),("#","SSU","#","SH UW"),
 ("#","SED"," ","Z D"),("#","S","#","Z"),("","SAID","","S EH D"),("^","SION","","SH AX N"),("","S","S",""),(".","S"," ","Z"),("#:.E","S"," ","Z"),
 ("#:^##","S"," ","Z"),("#:^#","S"," ","S"),("U","S"," ","S"),(" :#","S"," ","Z"),(" ","SCH","","S K"),("","S","C+",""),("#","SM","","Z M"),("","S","","S")]),
('T', &[(" ","THE"," ","DH AX"),("","TO"," ","T UW"),("","THAT"," ","DH AE T"),(" ","THIS"," ","DH IH S"),(" ","THEY","","DH EY"),(" ","THERE","","DH EH R"),
 ("","THER","","DH ER"),("","THEIR","","DH EH R"),(" ","THAN"," ","DH AE N"),(" ","THEM"," ","DH EH M"),(" ","THESE"," ","DH IY Z"),(" ","THEN","","DH EH N"),
 ("","THROUGH","","TH R UW"),("","THOSE","","DH OW Z"),("","THOUGH"," ","DH OW"),(" ","THUS","","DH AH S"),("","TH","","TH"),("#:","TED"," ","T IH D"),
 ("S","TI","#N","CH"),("","TI","O","SH"),("","TI","A","SH"),("","TIEN","","SH AX N"),("","TUR","#","CH ER"),("","TU","A","CH UW"),(" ","TWO","","T UW"),("","TCH","","CH"),("","TT","","T"),("","T","","T")]),
('U', &[(" ","UN","I","Y UW N"),(" ","UN","","AH N"),(" ","UPON","","AX P AO N"),("@","UR","#","UH R"),("","UR","#","Y UH R"),("","UR","","ER"),("","U","^ ","AH"),
 ("","U","^^","AH"),("","UY","","AY"),(" G","U","#",""),("G","U","%",""),("G","U","#","W"),("#N","U","","Y UW"),("@","U","","UW"),("","U","","Y UW")]),
('V', &[("","VIEW","","V Y UW"),("","V","","V")]),
('W', &[(" ","WERE","","W ER"),("","WA","S","W AA"),("","WA","T","W AA"),("","WHERE","","W EH R"),("","WHAT","","W AH T"),("","WHOL","","HH OW L"),("","WHO","","HH UW"),
 ("","WH","","W"),("","WAR","","W AO R"),("","WOR","^","W ER"),("","WR","","R"),("","W","","W")]),
('X', &[(" ","X","","Z"),("","X","","K S")]),
('Y', &[("","YOUNG","","Y AH NX"),(" ","YOU","","Y UW"),(" ","YES","","Y EH S"),(" ","Y","","Y"),("#:^","Y"," ","IY"),("#:^","Y","I","IY"),(" :","Y"," ","AY"),
 (" :","Y","#","AY"),(" :","Y","^+:#","IH"),(" :","Y","^#","AY"),("","Y","","IH")]),
('Z', &[("","ZZ","","Z"),("","Z","","Z")]),
];

/// Common words the rules get wrong, plus words people actually type here.
#[rustfmt::skip]
static WORDS: &[(&str, &str)] = &[
("HELLO","HH EH L OW"),("HI","HH AY"),("HEY","HH EY"),("LOL","L AA L"),("OK","OW K EY"),("OKAY","OW K EY"),("VOXSHIFT","V AA K S SH IH F T"),("DISCORD","D IH S K AO R D"),
("ROBOT","R OW B AA T"),("COMPUTER","K AX M P Y UW T ER"),("MUSIC","M Y UW Z IH K"),("VOICE","V OY S"),("VIDEO","V IH D IY OW"),("GAME","G EY M"),("GAMES","G EY M Z"),("GUYS","G AY Z"),
("SOUND","S AW N D"),("SOUNDS","S AW N D Z"),("MICROPHONE","M AY K R AX F OW N"),("PLEASE","P L IY Z"),("THANKS","TH AE NX K S"),("SORRY","S AA R IY"),("EVERYONE","EH V R IY W AH N"),
("SOMETHING","S AH M TH IH NX"),("NOTHING","N AH TH IH NX"),("BECAUSE","B IH K AO Z"),("LOVE","L AH V"),("COME","K AH M"),("DONE","D AH N"),("NONE","N AH N"),("GONE","G AO N"),
("GIVE","G IH V"),("LIVE","L IH V"),("LIVES","L IH V Z"),("SAYS","S EH Z"),("WAS","W AH Z"),("IS","IH Z"),("HIS","HH IH Z"),("HAS","HH AE Z"),("AS","AE Z"),("ARE","AA R"),
("YOUR","Y AO R"),("OUR","AW ER"),("THEIR","DH EH R"),("WOMAN","W UH M AX N"),("WOMEN","W IH M AX N"),("FRIEND","F R EH N D"),("FRIENDS","F R EH N D Z"),("WORLD","W ER L D"),("WORK","W ER K"),
("WORD","W ER D"),("HEAD","HH EH D"),("DEAD","D EH D"),("READY","R EH D IY"),("HEART","HH AA R T"),("BEAR","B EH R"),("WEAR","W EH R"),("GREAT","G R EY T"),("BREAK","B R EY K"),
("TODAY","T AX D EY"),("TOMORROW","T AX M AA R OW"),("TONIGHT","T AX N AY T"),("MINUTE","M IH N AX T"),("PEOPLE","P IY P AX L"),("REALLY","R IY L IY"),("LITTLE","L IH T AX L"),("GOOD","G UH D"),
("BLOOD","B L AH D"),("FOOD","F UW D"),("MOVIE","M UW V IY"),("PHONE","F OW N"),("SURE","SH UH R"),("CAN'T","K AE N T"),("DON'T","D OW N T"),("WON'T","W OW N T"),("I'M","AY M"),("IT'S","IH T S"),
("YOU'RE","Y AO R"),("THEY'RE","DH EH R"),("WE'RE","W IY R"),("LET'S","L EH T S"),("THAT'S","DH AE T S"),("WHAT'S","W AH T S"),("DIDN'T","D IH D AX N T"),("DOESN'T","D AH Z AX N T"),("ISN'T","IH Z AX N T"),
("ACTIVATED","AE K T IH V EY T IH D"),("HAVE","HH AE V"),("ANOTHER","AX N AH DH ER"),("MOTHER","M AH DH ER"),("BROTHER","B R AH DH ER"),("FATHER","F AA DH ER"),("SEVEN","S EH V AX N"),("ZERO","Z IH R OW"),
("ELEVEN","IH L EH V AX N"),("FOUR","F AO R"),("FIVE","F AY V"),("NINE","N AY N"),("HUNDRED","HH AH N D R AX D"),("THOUSAND","TH AW Z AX N D"),("MILLION","M IH L Y AX N"),("SOUNDBOARD","S AW N D B AO R D"),
("TEST","T EH S T"),("TESTING","T EH S T IH NX"),("LAUGH","L AE F"),("ENOUGH","IH N AH F"),("STREAM","S T R IY M"),("MIC","M AY K"),("BEHIND","B IH HH AY N D"),("FROM","F R AH M"),("ALIEN","EY L IY AX N"),
("CHANGE","CH EY N JH"),("CHANGER","CH EY N JH ER"),("DANGER","D EY N JH ER"),("BUTTON","B AH T AX N"),("COMING","K AH M IH NX"),("THE","DH AX"),("A","AX"),("HOW","HH AW"),("NOW","N AW"),("DOWN","D AW N"),("BROWN","B R AW N"),("TOWN","T AW N"),
("ABOUT","AX B AW T"),("AFTER","AE F T ER"),("ALL","AO L"),("ALWAYS","AO L W EY Z"),("BEEN","B IH N"),("COULD","K UH D"),("SHOULD","SH UH D"),("WOULD","W UH D"),("ONLY","OW N L IY"),("TIME","T AY M"),("USE","Y UW Z"),
];

fn vowel(c: u8) -> bool { b"AEIOUY".contains(&c) }
fn cons(c: u8) -> bool { c.is_ascii_uppercase() && !vowel(c) }

/// Checks a pattern to the left (walking backwards) or right of a position.
fn fits(pat: &[u8], w: &[u8], mut i: isize, left: bool) -> bool {
    let dir: isize = if left { -1 } else { 1 };
    let get = |i: isize| if i < 0 { b' ' } else { w.get(i as usize).copied().unwrap_or(b' ') };
    let n = pat.len();
    let mut k = 0;
    while k < n {
        let p = if left { pat[n - 1 - k] } else { pat[k] };
        let c = get(i);
        match p {
            b'#' => {
                if !vowel(c) { return false; }
                while vowel(get(i)) { i += dir; }
            }
            b':' => while cons(get(i)) { i += dir; },
            b'^' => { if !cons(c) { return false; } i += dir; }
            b'.' => { if !b"BDVGJLMNRWZ".contains(&c) { return false; } i += dir; }
            b'+' => { if !b"EIY".contains(&c) { return false; } i += dir; }
            b'&' => { if !b"SCGZXJH".contains(&c) { return false; } i += dir; }
            b'@' => { if !b"TSRDLZNJH".contains(&c) { return false; } i += dir; }
            b'%' => {
                let rest: Vec<u8> = (0..5).map(|j| get(i + j)).collect();
                let ok = [&b"ER "[..], b"E ", b"ES ", b"ED ", b"ING", b"ELY", b"ERS "].iter().any(|s| rest.starts_with(s));
                if !ok { return false; }
                return true;
            }
            _ => { if c != p { return false; } i += dir; }
        }
        k += 1;
    }
    true
}

pub fn word_sounds(word: &str, out: &mut Vec<&'static str>) {
    if let Some((_, p)) = WORDS.iter().find(|(w, _)| *w == word) {
        out.extend(p.split(' '));
        return;
    }
    let w: Vec<u8> = word.bytes().filter(|c| c.is_ascii_uppercase()).collect();
    let mut i = 0;
    'next: while i < w.len() {
        if let Some((_, rules)) = RULES.iter().find(|(l, _)| *l as u8 == w[i]) {
            for (l, m, r, snd) in rules.iter() {
                let m = m.as_bytes();
                if w[i..].starts_with(m) && fits(l.as_bytes(), &w, i as isize - 1, true) && fits(r.as_bytes(), &w, (i + m.len()) as isize, false) {
                    out.extend(snd.split(' ').filter(|s| !s.is_empty()));
                    i += m.len();
                    continue 'next;
                }
            }
        }
        i += 1;
    }
}

fn number(n: u64, out: &mut Vec<String>) {
    const ONES: [&str; 20] = ["ZERO", "ONE", "TWO", "THREE", "FOUR", "FIVE", "SIX", "SEVEN", "EIGHT", "NINE", "TEN", "ELEVEN", "TWELVE", "THIRTEEN", "FOURTEEN", "FIFTEEN", "SIXTEEN", "SEVENTEEN", "EIGHTEEN", "NINETEEN"];
    const TENS: [&str; 10] = ["", "", "TWENTY", "THIRTY", "FORTY", "FIFTY", "SIXTY", "SEVENTY", "EIGHTY", "NINETY"];
    match n {
        0..=19 => out.push(ONES[n as usize].into()),
        20..=99 => { out.push(TENS[n as usize / 10].into()); if n % 10 > 0 { number(n % 10, out) } }
        100..=999 => { number(n / 100, out); out.push("HUNDRED".into()); if n % 100 > 0 { number(n % 100, out) } }
        1000..=999_999 => { number(n / 1000, out); out.push("THOUSAND".into()); if n % 1000 > 0 { number(n % 1000, out) } }
        1_000_000..=999_999_999 => { number(n / 1_000_000, out); out.push("MILLION".into()); if n % 1_000_000 > 0 { number(n % 1_000_000, out) } }
        _ => n.to_string().bytes().for_each(|d| out.push(ONES[(d - b'0') as usize].into())),
    }
}

#[derive(Debug, PartialEq)]
pub enum Token {
    Word(Vec<&'static str>),
    /// A short or long stop. `true` = the sentence was a question.
    Pause(f32, bool),
}

const LETTERS: [&str; 26] = ["EY", "B IY", "S IY", "D IY", "IY", "EH F", "JH IY", "EY CH", "AY", "JH EY", "K EY", "EH L", "EH M", "EH N", "OW", "P IY", "K Y UW", "AA R", "EH S", "T IY", "Y UW", "V IY", "D AH B AX L Y UW", "EH K S", "W AY", "Z IY"];

pub fn text_to_sounds(text: &str) -> Vec<Token> {
    let mut out = vec![];
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut Vec<Token>| {
        if cur.is_empty() { return; }
        let w = std::mem::take(cur);
        let w = w.trim_matches('\'').to_string();
        if w.is_empty() { return; }
        if w.bytes().all(|c| c.is_ascii_digit()) {
            let mut names = vec![];
            match w.parse::<u64>() { Ok(n) if w.len() < 12 && !(w.len() > 1 && w.starts_with('0')) => number(n, &mut names), _ => w.bytes().for_each(|d| number((d - b'0') as u64, &mut names)) }
            for n in names { let mut s = vec![]; word_sounds(&n, &mut s); out.push(Token::Word(s)); }
            return;
        }
        let up = w.to_ascii_uppercase();
        let mut s = vec![];
        let known = WORDS.iter().any(|(k, _)| *k == up);
        if !known && !up.bytes().any(vowel) {
            for c in up.bytes().filter(|c| c.is_ascii_uppercase()) { s.extend(LETTERS[(c - b'A') as usize].split(' ')); }
        } else {
            word_sounds(&up, &mut s);
        }
        if !s.is_empty() { out.push(Token::Word(s)); }
    };
    for c in text.chars() {
        // Read accented letters as their plain form.
        let c = match c { 'à'..='å' | 'À'..='Å' => 'a', 'è'..='ë' | 'È'..='Ë' => 'e', 'ì'..='ï' | 'Ì'..='Ï' => 'i', 'ò'..='ö' | 'Ò'..='Ö' => 'o', 'ù'..='ü' | 'Ù'..='Ü' => 'u', 'ç' | 'Ç' => 's', 'ñ' | 'Ñ' => 'n', '’' => '\'', c => c };
        let digit = c.is_ascii_digit();
        if c.is_ascii_alphabetic() || c == '\'' || digit {
            if cur.chars().last().is_some_and(|l| l.is_ascii_digit() != digit) { flush(&mut cur, &mut out); }
            cur.push(c);
            continue;
        }
        flush(&mut cur, &mut out);
        let word = match c { '&' => "AND", '%' => "PERCENT", '+' => "PLUS", '=' => "EQUALS", '@' => "AT", '$' => "DOLLARS", _ => "" };
        if !word.is_empty() { let mut s = vec![]; word_sounds(word, &mut s); out.push(Token::Word(s)); }
        match c {
            '.' | '!' | '\n' | ';' => out.push(Token::Pause(0.34, false)),
            '?' => out.push(Token::Pause(0.34, true)),
            ',' | ':' | '-' | '(' | ')' => out.push(Token::Pause(0.16, false)),
            _ => {}
        }
    }
    flush(&mut cur, &mut out);
    out
}
