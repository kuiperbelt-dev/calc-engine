use calc_engine::{Base, ErrorKind, Word, WordSize, evaluate_int, prefixed, rebase};

fn w(size: WordSize, signed: bool) -> Word {
    Word { size, signed }
}

const U8: fn() -> Word = || w(WordSize::Byte, false);
const I8: fn() -> Word = || w(WordSize::Byte, true);
const U16: fn() -> Word = || w(WordSize::Word, false);
const U32: fn() -> Word = || w(WordSize::DWord, false);
const I32: fn() -> Word = || w(WordSize::DWord, true);
const U64: fn() -> Word = || w(WordSize::QWord, false);
const I64: fn() -> Word = || w(WordSize::QWord, true);

fn dec(expr: &str, word: Word) -> u64 {
    evaluate_int(expr, word, Base::Dec, None).unwrap_or_else(|e| panic!("{expr}: {e}"))
}

fn fails(expr: &str, word: Word) -> ErrorKind {
    evaluate_int(expr, word, Base::Dec, None)
        .expect_err(expr)
        .kind
}

#[test]
fn addition_and_subtraction_wrap_at_each_width() {
    assert_eq!(dec("255 + 1", U8()), 0);
    assert_eq!(dec("0 - 1", U8()), 0xFF);
    assert_eq!(dec("65535 + 2", U16()), 1);
    assert_eq!(dec("0 - 1", U32()), 0xFFFF_FFFF);
    assert_eq!(dec("18446744073709551615 + 1", U64()), 0);
    assert_eq!(dec("0 - 1", U64()), u64::MAX);
    assert_eq!(dec("16 * 16", U8()), 0);
    assert_eq!(dec("4294967295 * 4294967295", U32()), 1);
    assert_eq!(dec("18446744073709551615 * 2", U64()), u64::MAX - 1);
}

#[test]
fn signed_words_read_the_top_bit_as_the_sign() {
    assert_eq!(I8().number(dec("127 + 1", I8())), -128);
    assert_eq!(I8().number(dec("-128 - 1", I8())), 127);
    assert_eq!(I8().number(0xFF), -1);
    assert_eq!(U8().number(0xFF), 255);
    assert_eq!(I32().number(0x8000_0000), -2_147_483_648);
    assert_eq!(I64().number(u64::MAX), -1);
    assert_eq!(U64().number(u64::MAX), 18_446_744_073_709_551_615);
}

#[test]
fn a_typed_number_wider_than_the_word_is_refused() {
    assert_eq!(dec("255", U8()), 255);
    assert_eq!(fails("256", U8()), ErrorKind::Math);
    assert_eq!(fails("0x1_0000_0000", U32()), ErrorKind::Math);
    assert_eq!(fails("18446744073709551616", U64()), ErrorKind::Math);
}

#[test]
fn division_follows_the_sign_setting() {
    // 0xF9 is 249 unsigned and -7 signed.
    assert_eq!(dec("249 / 2", U8()), 124);
    assert_eq!(I8().number(dec("-7 / 2", I8())), -3);
    assert_eq!(I8().number(dec("-7 mod 2", I8())), -1);
    assert_eq!(dec("249 mod 2", U8()), 1);
    // The one quotient that does not fit wraps.
    assert_eq!(dec("-128 / -1", I8()), 0x80);
    assert_eq!(dec("-9223372036854775808 / -1", I64()), 1 << 63);
    assert_eq!(dec("-9223372036854775808 mod -1", I64()), 0);
    assert_eq!(fails("1 / 0", U8()), ErrorKind::Math);
    assert_eq!(fails("1 mod 0", I32()), ErrorKind::Math);
}

#[test]
fn bit_operators_stay_inside_the_word() {
    assert_eq!(dec("0xF0F0F0 xor 0x30CF1E", U32()), 0x00C0_3FEE);
    assert_eq!(dec("0b1100 and 0b1010", U8()), 0b1000);
    assert_eq!(dec("12 & 10 | 1", U8()), 9);
    assert_eq!(dec("12 or 3", U8()), 15);
    assert_eq!(dec("not 0", U8()), 0xFF);
    assert_eq!(dec("not 0", U32()), 0xFFFF_FFFF);
    assert_eq!(dec("~5", U64()), u64::MAX - 5);
    assert_eq!(dec("not(0x0F)", U16()), 0xFFF0);
}

#[test]
fn shifts_drop_bits_and_a_signed_right_shift_keeps_the_sign() {
    assert_eq!(dec("1 << 7", U8()), 0x80);
    assert_eq!(dec("1 << 8", U8()), 0);
    assert_eq!(dec("1 << 63", U64()), 1 << 63);
    assert_eq!(dec("1 << 64", U64()), 0);
    assert_eq!(dec("0x81 << 1", U8()), 0x02);
    assert_eq!(dec("0x80 >> 7", U8()), 1);
    assert_eq!(dec("0x80 >> 7", I8()), 0xFF);
    assert_eq!(dec("0x80 >> 1", I8()), 0xC0);
    assert_eq!(dec("0x80 >> 8", U8()), 0);
    assert_eq!(dec("0x80 >> 8", I8()), 0xFF);
    assert_eq!(dec("0x40 >> 100", I8()), 0);
    assert_eq!(dec("5 >> 0", U8()), 5);
    assert_eq!(fails("1 << -1", I8()), ErrorKind::Math);
}

#[test]
fn rotation_by_zero_and_by_the_width_changes_nothing() {
    for (word, value) in [
        (U8(), 0xA5u64),
        (U16(), 0xBEEF),
        (U32(), 0xDEAD_BEEF),
        (U64(), 0x0123_4567_89AB_CDEF),
    ] {
        let width = word.size.bits();
        for op in ["rol", "ror"] {
            for n in [0, width, 2 * width] {
                assert_eq!(
                    dec(&format!("{value} {op} {n}"), word),
                    value,
                    "{op} {n} at {width}"
                );
            }
        }
    }
}

#[test]
fn rotation_carries_the_end_bit_around() {
    assert_eq!(dec("0x81 rol 1", U8()), 0x03);
    assert_eq!(dec("0x81 ror 1", U8()), 0xC0);
    assert_eq!(dec("0x8001 rol 4", U16()), 0x0018);
    assert_eq!(dec("0x80000000 rol 1", U32()), 1);
    assert_eq!(dec("1 ror 1", U64()), 1 << 63);
    // A count past the width goes around again.
    assert_eq!(dec("0x81 rol 9", U8()), 0x03);
    // Signed words rotate the same bits.
    assert_eq!(dec("0x81 ror 1", I8()), 0xC0);
}

#[test]
fn operators_bind_as_in_c() {
    assert_eq!(dec("2 + 3 * 4", U8()), 14);
    assert_eq!(dec("1 << 2 + 1", U8()), 8);
    assert_eq!(dec("6 and 3 << 1", U8()), 6);
    assert_eq!(dec("1 or 2 xor 3 and 1", U8()), 3);
    assert_eq!(dec("(1 + 2) * 4", U8()), 12);
    assert_eq!(dec("-(1 + 2)", I8()), 0xFD);
    assert_eq!(dec("10 − 2 × 3 ÷ 2", U8()), 7);
    assert_eq!(dec("12 - 2 - 3", U8()), 7);
}

#[test]
fn bare_digits_are_read_in_the_chosen_base_and_prefixes_win() {
    let hex = |e| evaluate_int(e, U32(), Base::Hex, None).unwrap();
    assert_eq!(hex("FF + 1"), 0x100);
    assert_eq!(hex("0B"), 11);
    assert_eq!(hex("0o17"), 15);
    let bin = |e| evaluate_int(e, U32(), Base::Bin, None).unwrap();
    assert_eq!(bin("101 + 0x10"), 21);
    let oct = |e| evaluate_int(e, U32(), Base::Oct, None).unwrap();
    assert_eq!(oct("17"), 15);
    let e = evaluate_int("19", U32(), Base::Oct, None).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Syntax);
    assert_eq!(e.span, Some(0..2));
    assert_eq!(fails("A + 1", U32()), ErrorKind::Syntax);
}

#[test]
fn ans_stands_for_the_value_given() {
    assert_eq!(
        evaluate_int("ans + 1", U8(), Base::Dec, Some(255)).unwrap(),
        0
    );
    // A wider answer is cut to the word.
    assert_eq!(
        evaluate_int("ans", U8(), Base::Dec, Some(0x1FF)).unwrap(),
        0xFF
    );
    assert_eq!(fails("ans", U8()), ErrorKind::UnknownName);
}

#[test]
fn unfinished_and_unreadable_text_is_an_error() {
    assert_eq!(fails("", U8()), ErrorKind::NotMath);
    assert_eq!(fails("1 +", U8()), ErrorKind::Syntax);
    assert_eq!(fails("(1 + 2", U8()), ErrorKind::Syntax);
    assert_eq!(fails("1 2", U8()), ErrorKind::Syntax);
    assert_eq!(fails("2 ^ 3", U8()), ErrorKind::Syntax);
    assert_eq!(fails("1.5 + 1", U8()), ErrorKind::Syntax);
    assert_eq!(fails("rent + 1", U8()), ErrorKind::UnknownName);
    assert_eq!(fails(&"(".repeat(5000), U8()), ErrorKind::Syntax);
}

#[test]
fn the_four_bases_write_one_value() {
    let v = 0x00C0_3FEE;
    assert_eq!(U32().digits(v, Base::Hex), "00C03FEE");
    assert_eq!(U32().digits(v, Base::Dec), "12599278");
    assert_eq!(U32().digits(v, Base::Oct), "60037756");
    assert_eq!(
        U32().digits(v, Base::Bin),
        "00000000110000000011111111101110"
    );
    assert_eq!(U32().grouped(v, Base::Hex, Some(',')), "00C0 3FEE");
    assert_eq!(U32().grouped(v, Base::Dec, Some(',')), "12,599,278");
    assert_eq!(U32().grouped(v, Base::Dec, None), "12599278");
    assert_eq!(U32().grouped(v, Base::Oct, Some(',')), "60 037 756");
    assert_eq!(
        U32().grouped(v, Base::Bin, Some(',')),
        "0000 0000 1100 0000 0011 1111 1110 1110"
    );
    assert_eq!(I8().digits(0xFF, Base::Dec), "-1");
    assert_eq!(I8().digits(0xFF, Base::Hex), "FF");
    assert_eq!(I32().grouped(0xFFFF_FB2E, Base::Dec, Some('.')), "-1.234");
    assert_eq!(U8().digits(0, Base::Oct), "0");
}

#[test]
fn typed_text_of_a_value_reads_back() {
    for base in [Base::Hex, Base::Dec, Base::Oct, Base::Bin] {
        let text = I8().literal(0x9C, base);
        let back = evaluate_int(&text, I8(), Base::Dec, None).unwrap();
        assert_eq!(back, 0x9C, "{text}");
    }
    assert_eq!(U32().literal(255, Base::Hex), "0xFF");
    assert_eq!(U32().literal(255, Base::Dec), "255");
}

#[test]
fn flipping_a_bit_and_counting_the_set_ones() {
    assert_eq!(U8().flip(0, 7), 0x80);
    assert_eq!(U8().flip(0x80, 7), 0);
    assert_eq!(U8().flip(0, 8), 0);
    assert_eq!(U64().flip(0, 63), 1 << 63);
}

#[test]
fn switching_the_base_rewrites_bare_numbers_only() {
    assert_eq!(rebase("255 + 16", Base::Dec, Base::Hex), "FF + 10");
    assert_eq!(rebase("FF and 0o11", Base::Hex, Base::Dec), "255 and 0o11");
    assert_eq!(rebase("ans rol 4", Base::Dec, Base::Bin), "ans rol 100");
    // In hexadecimal input 0b101 would read as the three digits after 0xB: it becomes 0x5.
    assert_eq!(rebase("0b101 + 3", Base::Dec, Base::Hex), "0x5 + 3");
    assert_eq!(rebase("0B101", Base::Oct, Base::Hex), "0x5");
    assert_eq!(rebase("0b101", Base::Hex, Base::Dec), "45313");
    // A number that does not read in the old base is left as typed.
    assert_eq!(rebase("9 + ", Base::Oct, Base::Dec), "9 + ");
}

#[test]
fn marking_the_base_makes_text_read_the_same_anywhere() {
    assert_eq!(
        prefixed("FF + 10 and ans", Base::Hex),
        "0xFF + 0x10 and ans"
    );
    assert_eq!(prefixed("17 rol 0b1", Base::Oct), "0o17 rol 0b1");
    assert_eq!(prefixed("12 + 3", Base::Dec), "12 + 3");
}
