//! Urdu and Hindi in the letters people text with. The second model writes what it hears in Hindi
//! letters, because those say exactly how a word sounds. Nobody wants to read that, so here it
//! becomes "awaz thori kam karo".

/// Words everybody spells the same way, and English ones.
const WORDS: &str = "है hai|हैं hain|में mein|मैं main|नहीं nahi|नही nahi|यह ye|ये ye|वह wo|वो wo|और aur|का ka|की ki|के ke|को ko|से se|कि ke|क्या kya|हां haan|तो to|भी bhi|ही hi|था tha|थी thi|थे the|हो ho|ना na|न na|बहुत bohat|हूं hoon|दो do|लो lo|क्यों kyun|क्यूं kyun|यहां yahan|वहां wahan|कहां kahan|जहां jahan|मुझे mujhe|तुम्हें tumhein|उन्हें unhein|इन्हें inhein|हमें humein|हम hum|पहले pehle|पहला pehla|पहली pehli|कहना kehna|कहा kaha|रहना rehna|रहने rehne|शहर shehar|मेहरबानी meherbani|ज्यादा zyada|ज़्यादा zyada|सब sab|अम्मी ammi|अब्बू abbu|भाई bhai|यार yaar|लिए liye|लिये liye|दीजिए dijiye|कीजिए kijiye|लीजिए lijiye|चाहिए chahiye|गए gaye|गई gayi|हुए hue|हुई hui|कोई koi|आई aayi|आए aaye|आऊं aaun|आऊंगा aaunga|आऊंगी aaungi|जाऊं jaun|जाऊंगा jaunga|जाऊंगी jaungi|जाए jaye|जाएगा jayega|जाएगी jayegi|आवाज awaz|नई nayi|इस्तांबुल Istanbul|क्रिकेट cricket|लाहौर Lahore|कराची Karachi|इस्लामाबाद Islamabad|पाकिस्तान Pakistan|इंडिया India|\
हे hey|हाय hi|हेलो hello|हैलो hello|बडी buddy|बड्डी buddy|ओके ok|प्लीज please|सॉरी sorry|थैंक्यू thank you|थैंक्स thanks|स्क्रीन screen|स्क्रीनशॉट screenshot|लाइट light|फोन phone|फॉन phone|मोबाइल mobile|कंप्यूटर computer|कम्प्यूटर computer|लैपटॉप laptop|लॉक lock|लोक lock|मैसेज message|मेसेज message|ईमेल email|इमेल email|मेल mail|टीचर teacher|मिनट minute|सेकंड second|फ्लाइट flight|फोल्डर folder|फाइल file|फाइलें files|वीडियो video|फोटो photo|गेम game|गेम्स games|ऐप app|एप app|ऐप्स apps|बैटरी battery|नोटिफिकेशन notification|नोटिफिकेशंस notifications|इंटरनेट internet|वाईफाई wifi|वाइफाई wifi|ब्लूटूथ bluetooth|डाउनलोड download|डाउनलोड्स downloads|अपलोड upload|सेटिंग setting|सेटिंग्स settings|पासवर्ड password|माउस mouse|कीबोर्ड keyboard|माइक mic|वॉल्यूम volume|ब्राइटनेस brightness|म्यूजिक music|सॉन्ग song|प्ले play|स्किप skip|स्टॉप stop|पॉज pause|ओपन open|क्लोज close|ऑन on|ऑफ off|सेव save|डिलीट delete|कॉपी copy|पेस्ट paste|सर्च search|टाइप type|सेंड send|रिप्लाई reply|पोस्ट post|कमेंट comment|लिंक link|वेबसाइट website|ब्राउजर browser|क्रोम Chrome|यूट्यूब YouTube|इंस्टाग्राम Instagram|इंस्टा Insta|व्हाट्सएप WhatsApp|वॉट्सएप WhatsApp|डिस्कॉर्ड Discord|स्पॉटिफाई Spotify|स्पोटिफाई Spotify|माइनक्राफ्ट Minecraft|क्लॉड Claude|जेमिनी Gemini|गूगल Google|डिस्क disk|ड्राइव drive|यूएसबी USB|स्लो slow|फास्ट fast|अपडेट update|इंस्टॉल install|एरर error|बग bug|कोड code|कोडिंग coding|प्रोजेक्ट project|डिजाइन design|थीम theme|कलर color|बटन button|विंडो window|टैब tab|पेज page|लिस्ट list|नोट note|नोट्स notes|रिमाइंडर reminder|अलार्म alarm|टाइमर timer|मीटिंग meeting|टाइम time|क्लास class|स्कूल school|कॉलेज college|यूनिवर्सिटी university|ऑफिस office|कॉल call|टेस्ट test|पेपर paper|एग्जाम exam|असाइनमेंट assignment|प्लान plan|आइडिया idea|प्रॉब्लम problem|इश्यू issue|डॉक्टर doctor|टिकट ticket|प्राइस price|डील deal|ऑर्डर order|बेस्ट best|नंबर number|लेट late|फ्री free|चेक check|शेयर share|स्टार्ट start|सिस्टम system|वर्जन version|मॉडल model|प्रॉम्प्ट prompt|कंट्रोलर controller|डार्क dark|नाइट night|मोड mode|फुल full";

const NUKTA: char = '\u{93c}';
const SILENT: char = '\u{94d}';

fn letter(c: char, dot: bool) -> Option<&'static str> {
    Some(match c {
        'क' if dot => "q",
        'ख' if dot => "kh",
        'ग' if dot => "gh",
        'ज' | 'झ' if dot => "z",
        // "thora", the way it is texted
        'ड' if dot => "r",
        'ढ' if dot => "rh",
        'फ' if dot => "f",
        'क' => "k",
        'ख' => "kh",
        'ग' => "g",
        'घ' => "gh",
        'ङ' | 'ञ' | 'ण' | 'न' => "n",
        'च' | 'छ' => "ch",
        'ज' => "j",
        'झ' => "jh",
        'ट' | 'त' => "t",
        'ठ' | 'थ' => "th",
        'ड' | 'द' => "d",
        'ढ' | 'ध' => "dh",
        'प' => "p",
        'फ' => "ph",
        'ब' => "b",
        'भ' => "bh",
        'म' => "m",
        'य' => "y",
        'र' => "r",
        'ल' | 'ळ' => "l",
        'व' => "w",
        'श' | 'ष' => "sh",
        'स' => "s",
        'ह' => "h",
        _ => return None,
    })
}

fn vowel(c: char) -> Option<&'static str> {
    Some(match c {
        'अ' => "a",
        'आ' | 'ा' => "aa",
        'इ' | 'ि' => "i",
        'ई' | 'ी' => "ee",
        'उ' | 'ु' => "u",
        'ऊ' | 'ू' => "oo",
        'ऋ' | 'ृ' => "ri",
        'ए' | 'े' | 'ऍ' | 'ॅ' => "e",
        'ऐ' | 'ै' => "ai",
        'ओ' | 'ो' | 'ऑ' | 'ॉ' => "o",
        'औ' | 'ौ' => "au",
        _ => return None,
    })
}

/// "a" that is there unless it is written away.
const HIDDEN: &str = "A";

fn word(text: &str) -> String {
    // The ones with a dot can be one letter or two, and there are two signs for the same nose.
    let mut w = String::new();
    for c in text.chars() {
        let (base, dot) = match c {
            '\u{958}' => ('क', true),
            '\u{959}' => ('ख', true),
            '\u{95a}' => ('ग', true),
            '\u{95b}' => ('ज', true),
            '\u{95c}' => ('ड', true),
            '\u{95d}' => ('ढ', true),
            '\u{95e}' => ('फ', true),
            'ँ' => ('ं', false),
            c => (c, false),
        };
        w.push(base);
        if dot {
            w.push(NUKTA);
        }
    }
    let bare: String = w.chars().filter(|c| *c != NUKTA).collect();
    for pair in WORDS.split('|') {
        let (from, to) = pair.split_once(' ').unwrap_or_default();
        if from == w || from == bare {
            return to.into();
        }
    }

    let signs: Vec<char> = w.chars().collect();
    let mut parts: Vec<(String, &str)> = Vec::new();
    let mut i = 0;
    while let Some(&c) = signs.get(i) {
        i += 1;
        let dot = signs.get(i) == Some(&NUKTA);
        if let Some(l) = letter(c, dot) {
            i += usize::from(dot);
            let v = match signs.get(i) {
                Some(&SILENT) => {
                    i += 1;
                    ""
                }
                Some(&s) if !('अ'..='औ').contains(&s) => vowel(s).inspect(|_| i += 1).unwrap_or(HIDDEN),
                _ => HIDDEN,
            };
            parts.push((l.into(), v));
        } else if let Some(v) = vowel(c) {
            parts.push((String::new(), v));
        } else if c == 'ं' {
            let next = signs.get(i);
            parts.push((if matches!(next, Some('प' | 'फ' | 'ब' | 'भ' | 'म')) { "m" } else { "n" }.into(), ""));
        } else if c == 'ः' {
            parts.push(("h".into(), ""));
        } else if let Some(n) = c.to_digit(10).or(('०'..='९').contains(&c).then(|| c as u32 - '०' as u32)) {
            parts.push((n.to_string(), ""));
        }
    }

    // The hidden a is silent at the end, and between two syllables that have a sound.
    let last = parts.len().saturating_sub(1);
    if last > 0 && parts[last].1 == HIDDEN {
        parts[last].1 = "";
    }
    for k in (1..last).rev() {
        if parts[k].1 == HIDDEN && !parts[k - 1].1.is_empty() && !parts[k + 1].1.is_empty() {
            parts[k].1 = "";
        }
    }

    // "yaad" and "theek" keep their long sound, "karna" and "zindagi" are texted short.
    let sounds = parts.iter().filter(|p| !p.1.is_empty()).count();
    let mut out = String::new();
    for (k, (l, v)) in parts.iter().enumerate() {
        let long = sounds == 1 && k < last || k == 0 && l.is_empty() && *v == "aa";
        out.push_str(l);
        out.push_str(match *v {
            HIDDEN => "a",
            "aa" if !long => "a",
            "ee" if !long => "i",
            "oo" if !long => "u",
            v => v,
        });
    }
    out.replace("chch", "ch").replace("chh", "ch").replace("tth", "th").replace("kkh", "kh").replace("jny", "gy")
}

fn theirs(c: char) -> bool {
    ('\u{900}'..='\u{97f}').contains(&c) && !matches!(c, '।' | '॥')
}

/// Everything in Hindi letters in Roman ones. What was in Roman letters stays.
pub fn roman(text: &str) -> String {
    let (mut out, mut now) = (String::new(), String::new());
    for c in text.chars().chain([' ']) {
        if theirs(c) {
            now.push(c);
            continue;
        }
        if !now.is_empty() {
            out.push_str(&word(&now));
            now.clear();
        }
        out.push(if matches!(c, '।' | '॥') { '.' } else { c });
    }
    out.trim().into()
}

/// How much of it is in Hindi letters, from 0 to 1. Who talks English gets English letters.
pub fn share(text: &str) -> f32 {
    let (mut a, mut b) = (0, 0);
    for w in text.split_whitespace() {
        match w.chars().find(|c| c.is_alphabetic() || theirs(*c)) {
            Some(c) if theirs(c) => a += 1,
            Some(_) => b += 1,
            None => {}
        }
    }
    a as f32 / (a + b).max(1) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_like_a_text_message() {
        for (from, to) in [
            ("आवाज़ थोड़ी कम करो।", "awaz thori kam karo."),
            ("Spotify खोलो", "Spotify kholo"),
            ("मुझे 20 मिनट बाद याद दिलाना कि अम्मी को फ़ोन करना है", "mujhe 20 minute baad yaad dilana ke ammi ko phone karna hai"),
            ("यार कुछ अच्छा सा गाना लगाओ", "yaar kuch acha sa gana lagao"),
            ("मेरी टीचर को ईमेल लिखो कि आज मैं बीमार हूँ", "meri teacher ko email likho ke aaj main bimar hoon"),
            ("लाहौर से इस्तांबुल की सबसे सस्ती फ़्लाइट ढूँढो", "Lahore se Istanbul ki sabse sasti flight dhundho"),
            ("कंप्यूटर लॉक कर दो", "computer lock kar do"),
            ("नहीं, मत भेजो", "nahi, mat bhejo"),
            ("ठीक है, यह काम कल करते हैं", "theek hai, ye kaam kal karte hain"),
            ("हे बडी, स्क्रीन की लाइट कम करो", "hey buddy, screen ki light kam karo"),
            ("ज़िंदगी बहुत मुश्किल है", "zindagi bohat mushkil hai"),
            ("५ बजे", "5 baje"),
            ("Open Chrome please.", "Open Chrome please."),
            ("", ""),
        ] {
            assert_eq!(roman(from), to, "{from}");
        }
    }

    #[test]
    fn no_hindi_letter_is_left() {
        let all: String = ('\u{900}'..='\u{97f}').collect();
        for w in [all.as_str(), "क्ष्", "्", "़", "ाा", "ऽ ॐ"] {
            assert!(!roman(w).chars().any(|c| ('\u{900}'..='\u{97f}').contains(&c)), "{w}");
        }
    }

    #[test]
    fn every_known_word_is_a_pair() {
        for pair in WORDS.split('|') {
            let (from, to) = pair.split_once(' ').unwrap_or_else(|| panic!("{pair}"));
            assert!(from.chars().all(theirs) && to.is_ascii() && !to.is_empty(), "{pair}");
            assert!(!from.contains('ँ'), "{pair}: it is looked up with the other sign");
        }
    }

    #[test]
    fn who_talks_english_is_not_read_as_hindi() {
        assert!(share("Turn the volume down.") == 0.0 && share("") == 0.0);
        assert!(share("Spotify खोलो") == 0.5 && share("WiFi on कर दो") == 0.5 && share("आज मौसम कैसा है") == 1.0);
    }
}
