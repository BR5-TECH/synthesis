# From a business need to a value

A business request often names a wish, not a need: "make refunds better", "we need AI in the support tool", "customers complain about checkout". Work that starts from a wish is hard to check, because nobody can say when it is done. Find the value first. Then the HLD features follow from it.

## The questions

Ask only the questions that the HLD, the specifications, and the discussion do not already answer. Give each question two or three likely answers, so the author can choose fast.

1. **Who?** Which user or role has the problem: a customer, an operator, an administrator, a partner system?
2. **What problem?** What does that user try to do, and what stops them now? Ask for one real example.
3. **Which outcome?** What is true for the user when the problem is solved? Say it as a result, not as a screen or a button.
4. **How do we know?** Which measure shows the outcome: a time, a count, a rate, an error that no longer happens. A measure can be approximate.
5. **What limits it?** Rules, laws, budgets, dates, and systems that the work must respect.
6. **What is not part of it?** The nearby wishes that this work does not include. These go to the out of scope of the feature.

## The value statement

Write the value as one or two sentences in this form:

> **Value:** `<who>` can `<outcome>`, so that `<business result>`. We know it works when `<measure>`.

Example:

> **Value:** a customer can get their money back for a small order without a call to support, so that support spends its time on hard cases. We know it works when most refunds below the limit complete in less than one minute.

## From the value to features

- One value can need several HLD features. Each feature is one decision that gives part of the value.
- Ask, for each feature: if we remove it, does the user still get the outcome? A feature whose removal changes nothing gives no value. Remove it or move it to another value.
- A quality is often a feature: "a refund never pays out twice" is a design decision with its own ID.
- When the author names a solution ("add a chat bot"), keep it as one option and ask which problem it solves. Write the HLD feature for the problem, and put the solution in its architecture note when the author chose it.

## When the author cannot answer

Some answers are not known yet. Do not invent them. Write the feature with what is known, and put each open question in the open decisions of the HLD with the feature ID that it blocks.
