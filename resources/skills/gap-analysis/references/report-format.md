# The report

Write the report in Markdown, in this order. Keep it short: the author reads it to decide, not to learn the whole project.

1. **Scope and sources.** One or two lines: the HLD files or capability, the specifications that you read, and the plan.
2. **Summary.** The counts of features by status, and the two or three gaps that matter most, in one short paragraph.
3. **By capability.** One table for each capability of the scope.
4. **Off-HLD.** The specified areas with no HLD feature, grouped by spec or area.
5. **Plan items to correct.** Each open plan item that is built, or built in part, with the requirements that prove it. Leave the section out where there is none.
6. **Open points.** The `unknown` features and the questions that the author must answer.
7. **Next steps.** The proposals that you offer (see `follow-up.md`).

## The table of a capability

```markdown
### Payments

| Feature | Status | Plan | Evidence | Gap |
| --- | --- | --- | --- | --- |
| PAY-1 Card checkout | covered | merged | `CHK-checkout.md` CHK-FR-04, CHK-FR-09 | none |
| PAY-3 Self-service refunds | partial | planned (F-14) | `RFD-refunds.md` RFD-FR-02 | no requirement for the refund limit or the audit record |
| PAY-4 Refund status | missing | unplanned | searched "PAY-4", "refund status", "refund email" | no specification and no plan item |
| PAY-5 Chargebacks | conflict | specified | `RFD-refunds.md` RFD-FR-11 | the spec refuses a refund after a chargeback; the HLD lets support decide |
```

- One row for each feature, in HLD order.
- The Gap column says what is missing or wrong in a few words, not what to do.
- Put a long explanation under the table, not in a cell.

## A diagram

A diagram is optional. Where the author asks for a visual summary, a Mermaid diagram can show the capabilities with their status (the `mermaid` skill). Keep the table as the record: a diagram holds no evidence.

## Where the report goes

Give the report in your comment. Where the author wants to keep it and your turn has a tool that edits a document of the project, offer to write it there, as a proposal that the author decides. In a Factory discussion only the HLD files can be edited, and a report does not belong in the HLD.
