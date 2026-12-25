use proptest::prelude::*;

use super::builders::{
    ActiveInput, InactiveInput, PictureInput, PrefDirInput, RlyParts, TextInput, build_rly,
};

/// why: mostly real pieces so the build stage is reached, with a tail of tags RailOS never writes.
fn wild_tag() -> impl Strategy<Value = i64> {
    prop_oneof![
        9 => 1i64..=146,
        1 => prop_oneof![
            prop::sample::select(vec![0i64, 17, -1, 147]),
            148i64..=400,
        ],
    ]
}

fn inactive_tag() -> impl Strategy<Value = i64> {
    prop_oneof![
        8 => prop::sample::select(vec![76i64, 77, 78, 79, 96, 97, 110, 124, 131, 144]),
        2 => wild_tag(),
    ]
}

/// why: a small grid makes pieces collide on one cell often; the extremes are RailOS's own coordinate limits.
fn coord() -> impl Strategy<Value = i64> {
    prop_oneof![
        9 => -3i64..=3,
        1 => prop::sample::select(vec![999_999i64, -1_000_001, 2_147_483_647, -2_147_483_648]),
    ]
}

fn name() -> impl Strategy<Value = String> {
    prop::sample::select(vec!["", "", "Central", "Depot", "Subway"]).prop_map(str::to_owned)
}

fn figure() -> impl Strategy<Value = i64> {
    prop_oneof![1i64..=500, prop::sample::select(vec![-1i64, 0, 100_000]),]
}

fn compass() -> impl Strategy<Value = i64> {
    prop_oneof![
        8 => prop::sample::select(vec![1i64, 2, 3, 4, 6, 7, 8, 9]),
        2 => -3i64..=15,
    ]
}

fn label() -> impl Strategy<Value = String> {
    prop::collection::vec(prop_oneof![0x20u8..=0x7e, 0xa0u8..=0xff], 0..=12)
        .prop_map(|bytes| bytes.into_iter().map(char::from).collect())
}

fn active_without_tv() -> impl Strategy<Value = ActiveInput> {
    (
        wild_tag(),
        coord(),
        coord(),
        -1i64..=14,
        [figure(), figure()],
        [figure(), figure()],
        name(),
        name(),
        prop::sample::select(vec!["", "3", "2", "G", "x"]).prop_map(str::to_owned),
    )
        .prop_map(
            |(tag, h, v, partner, lengths, speeds, location_name, active_name, marker)| {
                ActiveInput {
                    tv: 0,
                    tag,
                    h,
                    v,
                    partner: Some(partner),
                    lengths,
                    speeds,
                    location_name,
                    active_name,
                    marker,
                }
            },
        )
}

fn inactive() -> impl Strategy<Value = InactiveInput> {
    (inactive_tag(), coord(), coord(), name()).prop_map(|(tag, h, v, name)| InactiveInput {
        tag,
        h,
        v,
        name,
    })
}

fn text_input() -> impl Strategy<Value = TextInput> {
    (
        -100i64..=100,
        -100i64..=100,
        label(),
        prop::sample::select(vec!["Arial", ""]).prop_map(str::to_owned),
        0i64..=40,
        prop_oneof![
            0i64..=0xffffff,
            prop::sample::select(vec![-16_777_208i64, 0x100_0000, 0xffffff]),
        ],
        0i64..=15,
    )
        .prop_map(|(x, y, text, font, size, colour, style)| TextInput {
            x,
            y,
            text,
            font,
            size,
            colour,
            style,
        })
}

fn pref_dir() -> impl Strategy<Value = PrefDirInput> {
    (-1i64..=14, compass(), compass()).prop_map(|(tv, e_link, x_link)| PrefDirInput {
        tv,
        e_link,
        x_link,
    })
}

fn picture() -> impl Strategy<Value = PictureInput> {
    (
        prop::sample::select(vec!["logo.bmp", "map.png"]).prop_map(str::to_owned),
        coord(),
        coord(),
    )
        .prop_map(|(file, h, v)| PictureInput { file, h, v })
}

/// why: well-formed files with bad content reach the build stage, where plain random text never gets past the header.
pub fn arb_rly_parts() -> impl Strategy<Value = RlyParts> {
    (
        prop::collection::vec(active_without_tv(), 1..=12).prop_map(|list| {
            list.into_iter()
                .enumerate()
                .map(|(tv, mut el)| {
                    el.tv = tv as i64;
                    el
                })
                .collect()
        }),
        prop::collection::vec(inactive(), 0..=8),
        prop::collection::vec(text_input(), 0..=3),
        prop::collection::vec(pref_dir(), 0..=6),
        [coord(), coord()],
        prop::collection::vec(picture(), 0..=2),
    )
        .prop_map(
            |(active, inactive, texts, pref_dirs, home, graphics)| RlyParts {
                active,
                inactive,
                texts,
                pref_dirs,
                home,
                graphics,
            },
        )
}

pub fn arb_rly() -> impl Strategy<Value = String> {
    arb_rly_parts().prop_map(|parts| build_rly(&parts))
}

fn junk_line() -> impl Strategy<Value = String> {
    prop::sample::select(vec![
        "",
        "1e3",
        "-0",
        "12abc",
        " 7 ",
        "abc",
        "\0",
        "\r",
        "99999999999999999999",
        "2147483647",
        "-2147483648",
        "**Active elements**",
    ])
    .prop_map(str::to_owned)
}

#[derive(Debug, Clone)]
enum LineOp {
    Delete(usize),
    Duplicate(usize),
    Swap(usize, usize),
    Replace(usize, String),
    Insert(usize, String),
    Truncate(usize),
}

fn line_op() -> impl Strategy<Value = LineOp> {
    prop_oneof![
        any::<usize>().prop_map(LineOp::Delete),
        any::<usize>().prop_map(LineOp::Duplicate),
        (any::<usize>(), any::<usize>()).prop_map(|(a, b)| LineOp::Swap(a, b)),
        (any::<usize>(), junk_line()).prop_map(|(a, v)| LineOp::Replace(a, v)),
        (any::<usize>(), junk_line()).prop_map(|(a, v)| LineOp::Insert(a, v)),
        any::<usize>().prop_map(LineOp::Truncate),
    ]
}

fn apply_line_op(mut lines: Vec<String>, op: LineOp) -> Vec<String> {
    if lines.is_empty() {
        return lines;
    }
    let len = lines.len();
    match op {
        LineOp::Delete(at) => {
            lines.remove(at % len);
        }
        LineOp::Duplicate(at) => {
            let i = at % len;
            let copy = lines[i].clone();
            lines.insert(i, copy);
        }
        LineOp::Swap(a, b) => {
            lines.swap(a % len, b % len);
        }
        LineOp::Replace(at, value) => {
            lines[at % len] = value;
        }
        LineOp::Insert(at, value) => {
            lines.insert(at % len, value);
        }
        LineOp::Truncate(at) => {
            lines.truncate(at % len);
        }
    }
    lines
}

/// why: line-level damage of a real-shaped file is what a bad download or a hand edit produces.
pub fn mutate_lines(source: impl Strategy<Value = String>) -> impl Strategy<Value = String> {
    (source, prop::collection::vec(line_op(), 1..=4)).prop_map(|(body, ops)| {
        let lines: Vec<String> = body.split('\n').map(str::to_owned).collect();
        ops.into_iter().fold(lines, apply_line_op).join("\n")
    })
}

/// why: plain Latin-1 noise only checks the header path, so it is the cheapest arbitrary and the least useful one.
pub fn arb_latin1_junk() -> impl Strategy<Value = String> {
    prop::collection::vec(any::<u8>(), 0..=200)
        .prop_map(|bytes| bytes.into_iter().map(char::from).collect())
}

fn ttb_ref() -> impl Strategy<Value = String> {
    prop::sample::select(vec!["1A01", "1A02", "2B10", "5Z99", "LONGREF123", ""])
        .prop_map(str::to_owned)
}

fn place() -> impl Strategy<Value = String> {
    prop::sample::select(vec!["Central", "Depot", "Junction", ""]).prop_map(str::to_owned)
}

fn clock() -> impl Strategy<Value = String> {
    prop_oneof![
        8 => (0u8..=23, 0u8..=59).prop_map(|(h, m)| format!("{h:02}:{m:02}")),
        2 => prop::sample::select(vec!["99:59", "6:00", "", "24:00", "ab:cd"]).prop_map(str::to_owned),
    ]
}

fn cell_id() -> impl Strategy<Value = String> {
    (-9i32..=9, -9i32..=9).prop_map(|(h, v)| {
        format!(
            "{}{}-{}{}",
            if h < 0 { "N" } else { "" },
            h.abs(),
            if v < 0 { "N" } else { "" },
            v.abs()
        )
    })
}

fn ttb_number() -> impl Strategy<Value = String> {
    prop_oneof![
        8 => (0u32..=2000).prop_map(|n| n.to_string()),
        2 => prop::sample::select(vec!["abc", "", "1e3", "-5", "Infinity"]).prop_map(str::to_owned),
    ]
}

fn start_pair() -> impl Strategy<Value = String> {
    (cell_id(), cell_id()).prop_map(|(a, b)| format!("{a} {b}"))
}

fn ttb_action() -> impl Strategy<Value = String> {
    let body = prop_oneof![
        (clock(), start_pair()).prop_map(|(t, s)| format!("{t};Snt;{s}")),
        (clock(), start_pair()).prop_map(|(t, s)| format!("{t};Snt;{s};S")),
        (clock(), place()).prop_map(|(t, p)| format!("{t};{p}")),
        (clock(), clock(), place()).prop_map(|(t, u, p)| format!("{t};{u};{p}")),
        (clock(), place(), ttb_number()).prop_map(|(t, p, n)| format!("{t};{p};{n}")),
        (clock(), place()).prop_map(|(t, p)| format!("{t};pas;{p}")),
        clock().prop_map(|t| format!("{t};cdt")),
        (clock(), place()).prop_map(|(t, p)| format!("{t};dsc;{p}")),
        (clock(), ttb_number()).prop_map(|(t, n)| format!("{t};cms;{n}")),
        (
            clock(),
            prop::sample::select(vec![
                "fsp", "rsp", "jbo", "Fns", "Fjo", "F-nshs", "Sns", "Sfs", "Sns-fsh", "Frh-sh",
            ]),
            ttb_ref(),
        )
            .prop_map(|(t, w, r)| format!("{t};{w};{r}")),
        (
            clock(),
            prop::sample::select(vec!["fsp", "rsp"]),
            ttb_ref(),
            prop_oneof![
                (0u32..=120, 0u32..=120).prop_map(|(m, p)| format!("{m}-{p}")),
                prop::sample::select(vec!["", "50", "-", "half"]).prop_map(str::to_owned),
            ],
        )
            .prop_map(|(t, w, r, shares)| format!("{t};{w};{r};{shares}")),
        (
            clock(),
            prop::sample::select(vec!["Snt-sh", "Sns-sh", "Fns-sh"]),
            start_pair(),
            ttb_ref(),
        )
            .prop_map(|(t, w, s, r)| format!(
                "{t};{w};{};{r}",
                if w == "Snt-sh" { s } else { r.clone() }
            )),
        (clock(), cell_id(), cell_id()).prop_map(|(t, a, b)| format!("{t};Fer;{a} {b}")),
        prop::sample::select(vec!["Frh", "nonsense", ""]).prop_map(str::to_owned),
        clock().prop_map(|t| format!("{t};bogus;x")),
        (ttb_number(), ttb_number(), ttb_number()).prop_map(|(a, b, c)| format!("R;{a};{b};{c}")),
    ];
    (any::<bool>(), body).prop_map(
        |(warn, field)| {
            if warn { format!("W{field}") } else { field }
        },
    )
}

fn ttb_header() -> impl Strategy<Value = String> {
    (
        ttb_ref(),
        place(),
        prop::option::of(prop::collection::vec(ttb_number(), 5..=6)),
    )
        .prop_map(|(r, d, spec)| {
            let mut parts = vec![r, d];
            if let Some(spec) = spec {
                parts.extend(spec);
            }
            parts.join(";")
        })
}

pub fn arb_ttb_entry() -> impl Strategy<Value = String> {
    (ttb_header(), prop::collection::vec(ttb_action(), 0..=8)).prop_map(|(h, actions)| {
        let mut parts = vec![h];
        parts.extend(actions);
        parts.join(",")
    })
}

pub fn arb_live_ttb_entry() -> impl Strategy<Value = String> {
    arb_ttb_entry().prop_filter("live non-comment entry", |e| {
        let trimmed = e.trim();
        !trimmed.is_empty()
            && !trimmed.chars().all(|c| c == ',' || c.is_whitespace())
            && !trimmed.starts_with('*')
    })
}

pub fn arb_ttb() -> impl Strategy<Value = String> {
    (clock(), prop::collection::vec(arb_ttb_entry(), 0..=8)).prop_map(|(t, entries)| {
        let mut parts = vec!["RailOS timetable".to_owned(), t];
        parts.extend(entries);
        parts.push(String::new());
        parts.join("\0")
    })
}

fn split_keeping_delims(body: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    for ch in body.chars() {
        if (ch == ',' || ch == ';' || ch == '\0') && !current.is_empty() {
            fields.push(std::mem::take(&mut current));
        }
        current.push(ch);
    }
    if !current.is_empty() {
        fields.push(current);
    }
    fields
}

/// why: field-level damage inside entries, the way a hand-edited timetable goes wrong.
pub fn arb_ttb_mutated() -> impl Strategy<Value = String> {
    (
        arb_ttb(),
        prop::collection::vec((any::<usize>(), junk_line()), 1..=4),
    )
        .prop_map(|(body, edits)| {
            let mut fields = split_keeping_delims(&body);
            if fields.is_empty() {
                return body;
            }
            let len = fields.len();
            for (i, value) in edits {
                let k = i % len;
                let head = fields[k].chars().next();
                fields[k] = match head {
                    Some(d @ (',' | ';' | '\0')) => format!("{d}{value}"),
                    _ => value,
                };
            }
            fields.join("")
        })
}
