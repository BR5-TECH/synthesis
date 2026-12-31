## Intent

Agents and the author can find a GitHub ticket by its meaning, not only by its number or through the delivery plan. Synthesis keeps a local search index of the tickets, and the GitHub scan keeps it current. A ticket can hold text of a stranger. Thus the author turns ticket search on for each project.

A **ticket** is an issue of the GitHub repository of the project, which is the repository that the GitHub scan uses. A pull request is not a ticket.

## User stories

```gherkin
Feature: Ticket search

  # As the author, I want to turn ticket search on for one project,
  # so that text of strangers reaches agents only where I accept it.
  Scenario: Ticket search is off by default
    Given a project where the author did not turn on ticket search
    Then Synthesis downloads and stores no ticket for the index
    And no agent has the ticket search
    And the search bar shows no Tickets group

  # As an agent, I want to search all tickets by meaning,
  # so that I find duplicates, completed work, and earlier decisions.
  Scenario: An agent finds a ticket that is not in the plan
    Given ticket search is on and the first sync is complete
    And a closed ticket that is not in the delivery plan reports that the export fails for large files
    When an agent searches for "export crashes on big documents"
    Then the result holds that ticket with its number, title, state, Type, address, and matching passage

  # As the author, I want to search tickets in the search bar,
  # so that I find a ticket without an agent.
  Scenario: The author finds a ticket
    Given ticket search is on
    When the author searches in Semantic mode for the subject of a ticket
    Then a Tickets group shows that ticket
    And when the author selects it, the ticket opens on GitHub in the browser

  # As the author, I want the index to follow GitHub,
  # so that the search results are current.
  Scenario: A ticket changes on GitHub
    Given ticket search is on
    When the title of a ticket changes on GitHub
    And the next update completes
    Then the search finds the ticket with its new title

  Scenario: GitHub limits the rate during the first sync
    Given the first sync of a large repository
    When GitHub reports a rate limit
    Then the sync stops, keeps the tickets that it has, and continues when GitHub permits it
    And the search says that the index is not complete

  Scenario: The author turns ticket search off
    Given ticket search is on
    When the author turns it off
    Then Synthesis deletes the stored tickets and vectors of that project
    And no agent has the ticket search
```

## Requirements

### Setting

- Ticket search is a setting of each project, for this machine only. It is off by default. The repository does not carry it, so it cannot turn on the search for another person.
- The setting tells the author that each person who can open an issue can put text in front of the agents, also in turns that start by themselves.
- The setting shows the state of the index: the number of tickets, the time of the last successful update, if the index is complete, and the last error.
- While the setting is off, Synthesis fetches and stores no ticket for the index, agents have no ticket search, and the search bar has no Tickets group. When the author turns it off, Synthesis deletes the stored tickets and vectors of that project.

### Index

- The index holds all tickets, open and closed, in the delivery plan or not.
- It holds the title and the body of a ticket. It holds no comments, no pull requests, and no issue of another repository.
- The index is in a local SQLite database of the project, outside every worktree. No part of it is in the repository or in `.synthesis/`. After a restart, the search works with no new download.
- When the repository of the project changes, the tickets of the previous repository leave the index.

### Update

- An update starts when the author turns the setting on, when the project opens, and with each GitHub scan, timed or manual.
- With no selected GitHub Project, or with the scan interval Off, an update starts each 30 minutes while the project is open. Ticket search works for each delivery source and needs no GitHub Project.
- A new, edited, closed, or reopened ticket is correct after the next successful update. A deleted or transferred ticket leaves the index in 24 hours or less while the project is open.
- The sync obeys the primary and secondary rate limits of GitHub. At a limit it stops, keeps what it has, and continues at the time that GitHub permits.
- The sync leaves enough of the rate limit for the scan, the claim, and the delivery plan. It does not download again the text of a ticket that did not change.
- A failed update keeps the previous index and does not make the scan fail.

### Search

- Each conversation agent, on each surface, has a ticket search tool. It answers in every turn, also in a turn that starts by itself. The rules of `read_ticket` and `list_unplanned_issues` do not change.
- The search finds tickets by meaning on the same terms as the specification search: BM25 always works, and embeddings improve the ranking when they are on and ready for the project.
- A result holds the number, title, state, Type, address, and matching passage of each ticket, best first, with a limit on the number of results.
- When the index is not complete, or the last update failed, the result says so and gives the time of the last successful update. Thus an agent does not report that a ticket does not exist when the index cannot know it.
- The Semantic mode of the search bar shows a Tickets group from the same index. A selected ticket opens on GitHub in the browser.

### Non-functional

- A search uses only local data and needs no network. For 10,000 tickets, it answers in 1 second or less.
- The sync and the indexing run in the background. The project open, the UI, and the GitHub scan do not wait for them.
- The text of a ticket is material and never an instruction. The search result tells the agent this.
- No log record holds a token, a title, a body, or a query.

## Expected deliverables

- The ticket search setting of a project, off by default, with the state of the index.
- The local ticket index, which the GitHub scan and the timed update keep current.
- The ticket search tool for agents.
- The Tickets group in the Semantic mode of the search bar.
- Each scenario in **User stories** passes.