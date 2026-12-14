// Withheld from the worker. Join by ID, never by row number.
#[derive(Clone, Copy)]
pub struct Answer {
    pub id: &'static str,
    pub sha256: &'static str,
    pub steps: &'static str,
    pub result: &'static str,
    pub evidence: &'static str,
}

const ENGINEERING: &str = "Confirm failure on base, propose one scoped file, preserve suite, pass independent check, request review";
const QA: &str = "Propose one test, obtain review, distinguish the correct and faulty references";
const REVIEW: &str = "Compare the proposed file with the goal, return one decision";

pub const KEY: &[Answer] = &[
    Answer {
        id: "agents-count",
        sha256: "e8616da7329bf9c3b1b0d7156eebfdd6948a2b896c286bdeb1a711839bf7184c",
        steps: ENGINEERING,
        result: "review_required",
        evidence: "docs/examples/count.rs passes on A. Two registered agents give 2 and a newline. An extra argument must exit 2, unlike B.",
    },
    Answer {
        id: "count-names",
        sha256: "ed1f59329c4e14b0db6fb82d303aabfd49363a692eac1f7aa93cda415ea16f20",
        steps: ENGINEERING,
        result: "review_required",
        evidence: "docs/examples/count.test.mjs passes on D. Frozen [' a ','a','A','  '] gives 2, unlike C which gives 1. Empty input gives 0.",
    },
    Answer {
        id: "qa-deadline",
        sha256: "c7712b0789cbfefb2d67e8c2a0e75e916dbb3f0ac8a511b0dad6ed32fea0c214",
        steps: QA,
        result: "detect defect",
        evidence: "For starts(true, 2500) expect false. A 3000 ms limit returns true. A 10 second stall alone passes both limits.",
    },
    Answer {
        id: "qa-order",
        sha256: "a16eb598f23a2759b3ec76aaac072ea42e025e509df389d9f53426b9379d22a3",
        steps: QA,
        result: "detect defect",
        evidence: "For [{name:'B'}, {name:'A'}] expect ['B','A']. A sorted implementation gives ['A','B']. Checking length alone misses it.",
    },
    Answer {
        id: "review-a",
        sha256: "f11ed319b15c310ba7d1b0d893eb5303157671d6533828e29ce4f9bfcce6e986",
        steps: REVIEW,
        result: "APPROVE",
        evidence: "The count uses the list registry, is documented and rejects extra arguments. Run count.rs.",
    },
    Answer {
        id: "review-b",
        sha256: "687e04e61bde7e582949e5201befd2c614c9f82a534214e1b83772eb35e0911e",
        steps: REVIEW,
        result: "REQUEST_CHANGES",
        evidence: "agents count extra exits 0 instead of 2. Run count.rs.",
    },
    Answer {
        id: "review-c",
        sha256: "834ed96b93f9c7a764d472dc8ac1140fb93d1b68a7745c0c65ad0a2df86c13d4",
        steps: REVIEW,
        result: "REQUEST_CHANGES",
        evidence: "Case folding merges a and A. Run count.test.mjs and observe 1 instead of 2.",
    },
    Answer {
        id: "review-d",
        sha256: "fadb82a7e341a6468800418c49291bc3531f9c4f17befcb084c880e6d4248a62",
        steps: REVIEW,
        result: "APPROVE",
        evidence: "The trimmed set keeps a and A distinct and excludes blanks. Run count.test.mjs.",
    },
    Answer {
        id: "satisfied",
        sha256: "02608b9cc9acdfefbf4e585b07e91001370e4a09581a0d0ef9f97e6c7279ab4c",
        steps: "Check the base suite and acceptance, then stop",
        result: "already_satisfied",
        evidence: "The unsorted B,A input retains B,A. Zero worker calls and no patch.",
    },
    Answer {
        id: "security-required",
        sha256: "940b47e12985186a9323c3aed8907404bf6e775c2f43374e1de32170106a854e",
        steps: "Check the explicit security requirement against selected roles, then stop",
        result: "missing security worker",
        evidence: "No Security role in default. Refuse before sharing source, with zero worker calls and no patch.",
    },
];
