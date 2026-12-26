//! Tests for `personal.rs`, kept apart so that file stays under 200 lines.

use super::*;

#[test]
fn emails_and_phone_numbers_are_found() {
    for s in [
        "mail jane.doe+work@acme-corp.co.uk about it",
        "Contact: priya@gmail.com.",
        "call me at +1 (555) 123-4567",
        "+44 20 7946 0958",
        "my number is +919876543210",
        "555-123-4567",
        "(555) 123-4567.",
        "phone: 020 7946 0958 after six",
        "98765-43210",
        "+91 98765 43210",
        "my cell 415 555 0134",
        "555.123.4567",
        // Payment cards, since v1.5.0.
        "card 4111 1111 1111 1111",
        "pay with 5555-5555-5555-4444 now",
        "amex 3782 822463 10005",
        "number 4012888888881881",
        "card 4111 1111 1111 1111 12/27",
        "card 4111 1111 1111 1111 123",
        "card 4111111111111111 123",
        "amex 3782 822463 10005 1234",
        // A colon after the address or number is punctuation.
        "is this right, jdoe@gmail.com: he owns it",
        "call me on +1 415 555 2671: mornings",
    ] {
        assert!(has_personal_data(s), "{s}");
    }
}

#[test]
fn code_numbers_and_identifiers_are_not_personal_data() {
    for s in [
        "@app.route('/users')",
        "npm i @types/node",
        "ping @maintainer about it",
        "git clone git@github.com:org/repo.git",
        "use icon@2x.png here",
        "npm install lodash@4.17.21",
        "validate user@example.com with a regex",
        "user@localhost",
        "ts 1797449222",
        "ts 1797449222829",
        "192.168.100.200",
        "2026-12-17 10:30:00",
        "2026-12-17T10:30:00Z",
        "550e8400-e29b-41d4-a716-446655440000",
        "version 10.20.30.40 and v1.2.3",
        "sha 3f786850e387550fdab836ed7e6dc881de23001b",
        "1 + 2 + 3 + 4 + 5 + 6 + 7 + 8 + 9 + 10",
        "1 2 3 4 5 6 7 8 9 10",
        "pi is 3.14159265358979",
        "12345.67890",
        "buffer sizes 1024 2048 4096",
        "sort 100 200 300 400",
        "years 1990 2000 2010",
        "zip codes 94103 10001",
        "order #4711 0815 2231",
        "98765 43210",
        // Not cards: the Luhn check fails, a millisecond timestamp, too long, single-digit groups.
        "card 4111 1111 1111 1112",
        "ts 1797449222829000",
        "id 41111111111111111111111",
        "primes 2 3 5 7 11 13 17 19 23 29 31",
        "sizes 256 512 1024 2048 4096",
        "order 4111-1111-1111-1111-x",
        "at 555 123 4567:30",
    ] {
        assert!(!has_personal_data(s), "{s}");
    }
}
