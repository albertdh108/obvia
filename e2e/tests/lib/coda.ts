// A CODA bank statement (Febelfin, 128 columns), as the bank of the
// company would send it: one credit with a structured communication.

function record(parts: [number, string][]): string {
    const line = Array<string>(128).fill(" ");
    for (const [start, text] of parts) {
        [...text].forEach((ch, i) => (line[start - 1 + i] = ch));
    }
    return line.join("");
}

const amount = (cents: number) => String(Math.abs(cents) * 10).padStart(15, "0");
const sign = (cents: number) => (cents < 0 ? "1" : "0");

/** DDMMYY */
export function codaDate(iso: string): string {
    const [y, m, d] = iso.split("-");
    return `${d}${m}${y.slice(2)}`;
}

export interface Credit {
    cents: number;
    /** The 12 digits of the structured communication. */
    reference: string;
    counterpartyIban: string;
    counterpartyName: string;
}

/** One statement (number 1, opening balance 0) with one credit on `date`. */
export function codaStatement(
    accountIban: string,
    holder: string,
    date: string,
    credit: Credit,
): string {
    const d = codaDate(date);
    const { cents } = credit;
    return [
        record([[1, "00000"], [6, d], [12, "001"], [15, "05"], [128, "2"]]),
        record([
            [1, "12"], [3, "001"], [6, accountIban], [40, "EUR"], [43, sign(0)],
            [44, amount(0)], [59, d], [65, holder], [126, "001"],
        ]),
        record([
            [1, "21"], [3, "0001"], [7, "0000"], [11, "REF00010000"], [32, sign(cents)],
            [33, amount(cents)], [48, d], [54, "00150000"], [62, "1"],
            [63, "101" + credit.reference], [116, d], [122, "001"], [126, "1"],
        ]),
        record([
            [1, "23"], [3, "0001"], [7, "0000"], [11, credit.counterpartyIban], [45, "EUR"],
            [48, credit.counterpartyName], [126, "0"],
        ]),
        record([
            [1, "8"], [2, "001"], [5, accountIban], [39, "EUR"], [42, sign(cents)],
            [43, amount(cents)], [58, d],
        ]),
        record([[1, "9"], [17, "000004"], [23, amount(0)], [38, amount(cents)], [128, "2"]]),
    ].join("\r\n");
}
