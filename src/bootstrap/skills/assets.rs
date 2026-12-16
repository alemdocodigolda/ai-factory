use super::Skill;

// Keep the standalone inventory in src so Factory's Rust review copies include it.
pub(super) const SOURCES: &str = "Factory skills v1 · adapted instructions · dispatch unchanged
sha256 covers embedded text including references. source-sha256 covers the upstream SKILL.md.
Portable guidance applies only to its stated role and trigger. No workflow runs here.
ponytail full · MIT · https://github.com/DietrichGebert/ponytail/blob/c01848810e995f356b91dfcf5d1d24fa8c5dda67/skills/ponytail/SKILL.md
ub-mode · MIT · https://github.com/unclebob/ub-mode/blob/3da62bf3fcfd2034de41f30d920d2739e566171f/SKILL.md
pstack 0.15.25 · MIT · https://github.com/cursor/plugins/tree/850d7f2e9f5e55dff7eb00a0a479337fe79eb22f/pstack
pstack-codex 0.1.0 · MIT · https://github.com/solimancifuentes/pstack-codex/tree/9d2841a9c318bf78ebc25b1eb1e78ac0b6c5c2bd/plugins/pstack-codex/skills
";

pub(super) const SKILLS: &[Skill] = &[
    Skill {
        id: "ponytail",
        policy: "[portable] default=yes mode=full roles=engineer,reviewer trigger=implementation,review requires=text",
        instructions: "Trace the requested outcome through every caller, test, fixture, configuration and export. Check compatibility, data loss and disclosure. Skip unnecessary additions. Reuse an existing project pattern, then a standard feature, then an installed dependency. Otherwise make the smallest readable change that meets the whole request. Fix a root cause once and remove speculative options and wrappers. Preserve boundary checks, error handling, security, accessibility and hardware calibration. Prefer the safer edge case. Test nontrivial logic. Explain why a shortcut is safe and when to replace it. Summarise the result, skipped checks and remaining risks.",
        reference: None,
    },
    Skill {
        id: "ub-mode",
        policy: "[portable] default=yes roles=engineer,qa,reviewer trigger=change,review requires=text,test-evidence,quality-evidence",
        instructions: "Give each decision one owner. Validate inputs once, represent valid states explicitly and isolate mutable data. Make retries safe. Start with the data shape and an observable failing test. Confirm the failure, fix only its cause, then simplify while tests stay green. If a reliable test is impractical, explain why and give a reproducible check. Check each small change through public behaviour. Use current coverage to verify Crapper below 10 per function. Review Dryer at 0.8 for duplication and Mutator for surviving and uncovered changes. Record the evidence, decisions and any checks still missing.",
        reference: None,
    },
    Skill {
        id: "pstack/architect",
        policy: "[portable] default=no roles=architect trigger=design requires=text",
        instructions: "Map inputs, constraints and callers. Sketch the smallest interface, types and error cases. Compare it with the existing design. Explain which decision belongs in each module and how to verify the change.",
        reference: Some("architect/references/design-red-flags.md"),
    },
    Skill {
        id: "pstack/tdd",
        policy: "[portable] default=no roles=qa,engineer trigger=requested-tdd,local-regression requires=text,test-evidence",
        instructions: "Choose one public behaviour and concrete input. Show that the current result fails the expected assertion for the right reason. Change the minimum code, repeat the assertion and check adjacent cases. If execution is unavailable, state what remains unverified.",
        reference: None,
    },
    Skill {
        id: "pstack/poteto-mode",
        policy: "[portable] default=no roles=engineer,qa trigger=intermittent-failure,regression requires=text,runtime-evidence",
        instructions: "Reproduce the symptom under its original conditions. List plausible causes and the observation that would distinguish them. Narrow the search with one change at a time. Report the cause, evidence and remaining uncertainty.",
        reference: Some("poteto-mode/playbooks/bug-fix.md"),
    },
    Skill {
        id: "pstack/blast-radius",
        policy: "[portable] default=no roles=reviewer,security trigger=impact-review requires=text,test-evidence",
        instructions: "Trace the changed assumption into callers beyond the diff. Pick the most exposed consumer and name the invariant it needs. Check an input that would break that invariant. Report the result or the precise gap before recommending release.",
        reference: None,
    },
    Skill {
        id: "pstack/interrogate",
        policy: "[coordinator-unavailable] default=no roles=reviewer trigger=independent-review requires=coordinator,independent-workers",
        instructions: "Assign independent reviewers distinct failure scenarios. Require an affected location, reproduction and smallest correction for each finding. Reconcile conflicting evidence before recommending changes.",
        reference: None,
    },
    Skill {
        id: "pstack/arena",
        policy: "[coordinator-unavailable] default=no roles=architect,reviewer trigger=alternative-designs requires=coordinator,isolated-candidates",
        instructions: "Fix the constraints and evaluation criteria first. Compare independent candidates against identical cases. Explain the selection, account for trade-offs and verify the combined result.",
        reference: None,
    },
    Skill {
        id: "pstack/swarm",
        policy: "[coordinator-unavailable] default=no roles=engineer,qa trigger=parallel-tasks requires=coordinator,isolated-workers",
        instructions: "Partition independent tasks with explicit boundaries and one owner per output. Account for completed, failed and unfinished work. Resolve overlaps and verify the integrated result.",
        reference: None,
    },
    Skill {
        id: "pstack/reflect",
        policy: "[coordinator-unavailable] default=no roles=reviewer trigger=lessons-learned requires=coordinator,approved-evidence",
        instructions: "Compare recurring mistakes in approved evidence. Identify the existing rule that could prevent each repeat. Draft the smallest revision with a counterexample and leave adoption to a human.",
        reference: None,
    },
];

// Self-contained adaptations of the two referenced notes at the same pstack-codex revision.
pub(super) const REFERENCES: &[(&str, &str)] = &[
    (
        "architect/references/design-red-flags.md",
        "Revise a design when callers must know hidden steps, several modules must change for one policy or a public type exposes storage details.",
    ),
    (
        "poteto-mode/playbooks/bug-fix.md",
        "Reject hypotheses contradicted by observations. Check the original reproduction after the fix. A different test cannot establish that the symptom disappeared.",
    ),
];

// Inventory only. The hash identifies the upstream SKILL.md, which is not bundled.
pub(super) const UNAVAILABLE: &[(&str, &str, &str)] = &[
    (
        "pstack/automate-me",
        "[host-unavailable] requires=personal-profile",
        "1562cde3baa984d3d5c6c4325f480d955736cee78d29cba43ab63784bdae7310",
    ),
    (
        "pstack/benchmark-checklist",
        "[unsupported] requires=unreviewed",
        "0928a291a374f6e129c2a02a54f4f38a6b71ebd2ecf6fefcf86a0a98c225cbc4",
    ),
    (
        "pstack/bro",
        "[unsupported] requires=unreviewed",
        "45f54bae83091e7893cb75e4085686bfb5f3ac756bd04871ec405558a7037b90",
    ),
    (
        "pstack/correct",
        "[unsupported] requires=unreviewed",
        "c591c42d050b0efac9d723ed638c6b83f22484f1fd8e5fd942136e99e80c21dc",
    ),
    (
        "pstack/create-verification-skill",
        "[unsupported] requires=unreviewed",
        "dc51f2fdb8531ecb886d3e7aa26fd15472251bdf0bf2e72a64d142c15f8d9cc7",
    ),
    (
        "pstack/figure-it-out",
        "[unsupported] requires=unreviewed",
        "a29f67a12a7d5f7179dd5776779a12caeb384edaddb392dc1c53ab480c1d8457",
    ),
    (
        "pstack/how",
        "[unsupported] requires=unreviewed",
        "a1495b6ed71d6d9398789a59c61467093d04b8ca3b20b12d868709ac6782f629",
    ),
    (
        "pstack/in-your-own-words",
        "[unsupported] requires=unreviewed",
        "57cc2b5c6827e05b07739212cf329d3ba2f46b88ae402736463fb4bff3a360e3",
    ),
    (
        "pstack/ketchup",
        "[unsupported] requires=unreviewed",
        "b445a779e9fbfea1b75832fd339d891809434600244a07cc285566145451af70",
    ),
    (
        "pstack/maintain-verification-skill",
        "[unsupported] requires=unreviewed",
        "b0d88ef796a735f4179bcbb1133d9dfc89667a03d4987ce1d71dc05152633c6c",
    ),
    (
        "pstack/make-bot-ui",
        "[host-unavailable] requires=bot-integration",
        "f7106b1d9f884a42ac4d59902bb5ba52ba477cb0604659882b81fda11eb5c718",
    ),
    (
        "pstack/no-comments",
        "[unsupported] requires=unreviewed",
        "932706abde4ffbd2b63d207d8de344db7954c06bc97523afc30fe40b89ae29b7",
    ),
    (
        "pstack/poteto-help",
        "[unsupported] requires=unreviewed",
        "a224e39b9d490cb683b872d33c007c86c107309698e34bbcd681384bc4b95ac9",
    ),
    (
        "pstack/principle-attack-the-premise",
        "[unsupported] requires=unreviewed",
        "d70f166cc101bb2c2ea5a037f7ea4ab02bae7010977abe333eec71db47329325",
    ),
    (
        "pstack/principle-boundary-discipline",
        "[unsupported] requires=unreviewed",
        "8d036aff69550801dca56bd7d9e8df8fb259ea605c64c2519326d3d5d8beee3b",
    ),
    (
        "pstack/principle-build-the-lever",
        "[unsupported] requires=unreviewed",
        "a660a5763ae0e31f5775781e55a13d367badfbcc01678843622642266966268b",
    ),
    (
        "pstack/principle-encode-lessons-in-structure",
        "[unsupported] requires=unreviewed",
        "0b67b8accba6875950ed4a5b98031b6947b2286648b25e1329716ff3ef89840e",
    ),
    (
        "pstack/principle-exhaust-the-design-space",
        "[unsupported] requires=unreviewed",
        "66a4a7612fcb0d7e4b6587038a1931701a4b8e9ccf37bfb5a7ce68a51e220559",
    ),
    (
        "pstack/principle-experience-first",
        "[unsupported] requires=unreviewed",
        "41343012463a0ff04add9db26c3794ecacfd434502496ecc8cf80c4031a9c40b",
    ),
    (
        "pstack/principle-explain-the-number",
        "[unsupported] requires=unreviewed",
        "1c552ac975eed481332a1d73b0f63790c075e53379f63e7e0027fb8ef41ebfd1",
    ),
    (
        "pstack/principle-fix-root-causes",
        "[unsupported] requires=unreviewed",
        "f40c1cb80f62854e1d719e542563d43f0afbc1ad6e97a11ad9f9726a2c3943f5",
    ),
    (
        "pstack/principle-foundational-thinking",
        "[unsupported] requires=unreviewed",
        "c059cec041528862b4d515ff3862027796b234cdd94794474db6a95aef470f24",
    ),
    (
        "pstack/principle-guard-the-context-window",
        "[unsupported] requires=unreviewed",
        "d981c5b7b13910f2066d3a54431b43acae30b9b1af8e7334ff958ed99905a09f",
    ),
    (
        "pstack/principle-laziness-protocol",
        "[unsupported] requires=unreviewed",
        "060bb4080c88ddf2c4e3e72fd6755e1a9ba51fa6016289098c18f9470cafca68",
    ),
    (
        "pstack/principle-make-operations-idempotent",
        "[unsupported] requires=unreviewed",
        "a17368a6f850969072ec7d3b0b11728f070b6f3d8857eddc066cc270c55358d7",
    ),
    (
        "pstack/principle-migrate-callers-then-delete-legacy-apis",
        "[unsupported] requires=unreviewed",
        "c4ec232a889ae33ac5d324ba0c141bb1ba80db6e2eda8bf3345490d2068fb5e5",
    ),
    (
        "pstack/principle-minimize-reader-load",
        "[unsupported] requires=unreviewed",
        "d2a8830759646200281edd25d99b23388def65860b48e53be6dc52ac29abbbf4",
    ),
    (
        "pstack/principle-model-the-domain",
        "[unsupported] requires=unreviewed",
        "f8cb68f7dc1513d674c930281ec02515586d4045f4e24e362faafef205655b34",
    ),
    (
        "pstack/principle-never-block-on-the-human",
        "[unsupported] requires=unreviewed",
        "75d3b499d9488bed25ee86de291e352c36b7da061b456ae50e640c649422042f",
    ),
    (
        "pstack/principle-outcome-oriented-execution",
        "[unsupported] requires=unreviewed",
        "d5f7f81b53124b7ac7eeccc5142aee615687795094e5a6468bdc2895037b5e37",
    ),
    (
        "pstack/principle-prove-it-works",
        "[unsupported] requires=unreviewed",
        "3fb0fedb933d1197c8007919d0c62e446f0f03c1fe634b769af97d5d4be83218",
    ),
    (
        "pstack/principle-redesign-from-first-principles",
        "[unsupported] requires=unreviewed",
        "8d1db3ae590dcf972307b23c5666d8aa10878b939fc9d8e5f4ff7394e3f5622b",
    ),
    (
        "pstack/principle-separate-before-serializing-shared-state",
        "[unsupported] requires=unreviewed",
        "3fbb0af3ff361cb024e2f1a68322e90727c0c2298bb84a7920a6e23091cf4a4e",
    ),
    (
        "pstack/principle-sequence-verifiable-units",
        "[unsupported] requires=unreviewed",
        "5f17788026c7347e4fc8150bb98d3741acc4c3554f319f3505da6a1d06a1bb55",
    ),
    (
        "pstack/principle-subtract-before-you-add",
        "[unsupported] requires=unreviewed",
        "d09464e99941c7521a1e6601640cafac3575b22e72c56dfb6f2bd8697d262758",
    ),
    (
        "pstack/principle-test-behavior-not-implementation",
        "[unsupported] requires=unreviewed",
        "6193e09553baa7c36636d61d44bcf90ca78bbe910b83a7fb2bfe76bab428bd99",
    ),
    (
        "pstack/principle-type-system-discipline",
        "[unsupported] requires=unreviewed",
        "e4756cdb8153ff60f08bda2151bbf064ba404ebd6e656a75c1d1ee7cad285558",
    ),
    (
        "pstack/recall",
        "[host-unavailable] requires=chat-history",
        "ef8d46bda3e6e144bb856677aefb9993c03d644b7ffdeadee6354f4b127e6365",
    ),
    (
        "pstack/setup-pstack",
        "[host-unavailable] requires=profile-write",
        "81b7c7074740fafda7a30a998b465e766e10cdf4356dc1895a5c19b96d8a0820",
    ),
    (
        "pstack/sharpen",
        "[unsupported] requires=unreviewed",
        "b028ad95f9f41115cbfb7d9e7957557a8e23816f2be77c0568d91baabcfcb10d",
    ),
    (
        "pstack/show-me-your-work",
        "[unsupported] requires=unreviewed",
        "343761f6fe89026283c5c4efcc2c3b0400117ef3e5ff571382895c8f8dfa312c",
    ),
    (
        "pstack/teach",
        "[unsupported] requires=unreviewed",
        "faced4b7de162f87d2ef2c66e398ed0ba64ebfdb8b24dd331f845de1b3dfef0a",
    ),
    (
        "pstack/technical-writing",
        "[unsupported] requires=unreviewed",
        "d270dd90e7b31922b2ddd50080fe57c6d5795fba35104259106cf37d737335c3",
    ),
    (
        "pstack/typescript-best-practices",
        "[unsupported] requires=unreviewed",
        "6ac5bb28183330b69c2bc8d09f116e0384870e60a896a4aa9efb67e910338bf2",
    ),
    (
        "pstack/unslop",
        "[unsupported] requires=unreviewed",
        "c18ead5885ea75fe5b390e45a7afb77976e5330cda516af8d2cf4afaa709e8ed",
    ),
    (
        "pstack/why",
        "[unsupported] requires=unreviewed",
        "ca64b7ad559f9bdce41492e99b5d31df2cf3af4cf55593d490c3f3355564169b",
    ),
];

pub(super) const NOTICE: &str = r#"MIT License

Ponytail
Copyright (c) 2026 DietrichGebert
UB Mode
Copyright (c) 2026 Robert C. Martin
Original pstack
Copyright (c) 2026 Lauren Tan
Independent Codex and Dots port and distribution tooling
Copyright (c) 2026 Soliman Cifuentes

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
"#;
