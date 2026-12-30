/** The text of each setting that has no note in src/settingsCatalog.ts (DOC-FR-PLMX). */
export const SETTING_TEXTS = {
  "global/appearance/theme":
    "The colours of the application: Light, Dark, or System, which follows your operating system. The default is System.",
  "global/voice-ai/ptt-behaviour":
    "How Push-to-Talk records. With Hold, it records while you hold the key. With Toggle, one press starts and the next press stops. The default is Hold.",
  "global/voice-ai/ptt-hotkey":
    "The key that starts Push-to-Talk. Select it, then press a function key, or a key together with a modifier. With Hold, the Command key of macOS cannot be part of it. The default is Ctrl+Shift+Space on each system.",
  "global/voice-ai/spoken-language":
    "The language that you speak. With a language selected, agents also speak to you in it. What you say is translated into the language of the document before it posts. The default is Auto.",
  "global/voice-ai/microphone":
    "The microphone for voice mode. Select Test microphone to see its level. The default is the microphone of the system.",
  "global/voice-ai/speaker":
    "Where the voice of an agent plays. Where Synthesis cannot select a speaker, the voice uses the output of the system. The default is System default.",
  "project/github-polling/github-project":
    "The GitHub Project that the Git panel reads ready issues from. With None, Synthesis reads no issues.",
  "project/github-polling/ready-status":
    "The status of an issue that can start. The Git panel shows the open issues of this repository that have it. The option Ready is selected first, where the Project has it.",
  "project/github-polling/in-progress-status":
    "The status that an issue gets when you claim it. The option In Progress is selected first, where the Project has it.",
  "project/github-polling/blocked-status":
    "An open issue with this status counts as blocked in the delivery plan. The option Blocked is selected first, where the Project has it.",
  "project/github-polling/polling-interval":
    "How often Synthesis reads the ready issues: each 1, 5, 15, 30, or 60 minutes. With Off, it reads them only when you select Refresh in the Git panel. The default is Off.",
  "project/github-polling/parent-types":
    "The issue Types that can be the parent when you publish a task as a sub-issue. At least one stays selected. The default is Feature.",
  "project/github-polling/sub-issue-type":
    "The issue Type of a task that you publish as a sub-issue. The default is Task.",
  "project/github-polling/milestone-policy":
    "The milestone of a sub-issue: the milestone of its parent, no milestone, or one that you select when you publish. The default is the milestone of the parent.",
  "project/github-polling/root-issue-type":
    "The issue Type that is selected first when you publish a task as an issue with no parent. You can select another one each time. The default is No Type.",
  "project/github-polling/note-issue-type":
    "The issue Type that is selected first when you publish a note. You can select another one each time. The default is Feature.",
  "project/delivery/untyped":
    "What an issue with no Type is in the plan: an epic, a feature, a task, or a defect. With Leave out and with Not set, these issues are not in the plan. With Not set, the Map also tells you how many there are. The default is Not set.",
  "global/isolation/mode":
    "Where the agents of implementation runs work. None uses a Docker container. Microsandbox adds a small virtual machine for each work stream; it needs a Mac with Apple Silicon, or Linux with KVM. The default is None.",
  "global/isolation/cpus":
    "How many CPU cores each virtual machine gets, from 1 to the number that this computer has. The default is 4, or all of them where there are fewer.",
  "global/isolation/ram":
    "How much memory each virtual machine gets, from 1 GB to all the memory of this computer. The default is 8 GB, or all of it where there is less.",
  "global/isolation/allowed-hosts":
    "Local addresses that an agent can reach while Block local network access is on. Enter an IP address, a range such as 10.0.0.0/8, or a host name. The list holds at most 64. The host of your Custom Gateway is always allowed.",
  "project/graduation/pass-budget":
    "How many times a run can work and review before it stops for you, from 1 to 10. It does not apply to runs that merge a work stream. The default is 2.",
  "project/graduation/stage-time-limit":
    "The longest time for one turn of an agent, from 30 minutes to 48 hours. The default is 3 hours.",
  "project/graduation/total-time-limit":
    "The longest working and reviewing time of one run, from 30 minutes to 96 hours. Time that the run waits does not count. The default is 5 hours.",
  "project/graduation/question-wait":
    "How long an agent waits for your answer before the run stops for the question, from no wait to 2 hours. This time does not count against the time limits. The default is 30 minutes.",
  "project/graduation/work-agent":
    "The coding agent that does the work of a run. Same as project uses the agent of this project. The choice is for your runs only.",
  "project/graduation/review-agent":
    "The coding agent that reviews the work. Same as project uses the agent of this project. The choice is for your runs only.",
  "project/graduation/reconciliation-agent":
    "The coding agent that joins a work stream with its source branch, when you update the stream and Git finds a conflict. Same as project uses the agent of this project. The Work agent corrects the conflicts of merges and pull requests.",
  "project/graduation/pr-maintenance-agent":
    "The coding agent that writes the text of a pull request. Same as project uses the agent of this project.",
  "project/graduation/drift-check-agent":
    "The coding agent that compares the HLD and the specifications with the code and the tests, and lists where they differ. It changes no file. Same as project uses the agent of this project.",
  "project/graduation/assisted-work":
    "Synthesis watches the pull request of a run. It updates the branch, and starts an agent to correct a failed check or a merge conflict. It never merges, and it does not react to comments. The default is off.",
  "project/graduation/assist-attempts":
    "How many times Assisted work tries to correct one pull request, from 1 to 10. The default is 3.",
  "project/factory/hld-files":
    "The Markdown files with the high-level design of the product, in order. With no file in the list, the Factory uses docs/HLD.md where it exists.",
  "project/factory/role-slots":
    "The agent that answers on each Factory page when you name nobody: Dashboard, Planning, Reconcile, and Architecture. The default for each is Gerald.",
  "project/factory/maintainer":
    "The agent of the Dashboard watches the runs of the Factory. It can send a message to a run, restart a turn that is stuck, and hold a task. Its turns use tokens. The default is off.",
  "project/execution/image-delivery":
    "How another machine gets the agent image. Ship sends the image from this computer. Build builds the Dockerfile of the project on that machine. Automatic builds where the project has a Dockerfile, and sends the image where it has none.",
  "global/docker/backend":
    "How Synthesis talks to Docker: directly to the Docker Engine, or through the docker command. Both use the same images. The default is Bollard / Docker Engine.",
  "global/docker/cli-path":
    "The full path of the docker program. Synthesis fills it in when it finds the program.",
  "global/docker/docker-status":
    "Shows if Docker answered, and its version. Select Verify after you change a Docker setting, because each change clears the result.",
  "project/docker/agent-environment":
    "What the agents of this project work in: one Docker image for each agent, or the dev container that the project defines. The choice is stored on this computer. The default is Vendor images.",
  "project/docker/docker-in-docker":
    "Lets an agent start containers of its own, for example for tests with Testcontainers. The agent then controls the Docker of this computer, unless Microsandbox gives it a separate one. Not available on Windows. The default is off.",
  "project/docker/docker-socket":
    "The path of the Docker socket on this computer. An empty field uses the usual path of your system.",
  "global/remote/relay":
    "The address of a relay server that you run, such as https://relay.example.com. Select Verify to check it. Synthesis only checks the address: you cannot connect a phone.",
  "project/indexing/reindex":
    "Shows the state of the search index of this project. Select Reindex… to build it again. The button works only while embeddings are on.",
};
