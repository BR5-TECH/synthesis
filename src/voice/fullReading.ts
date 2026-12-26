/**
 * The full reading of a comment (`VOM-voice-mode.md` VOM-FR-VKVC,
 * VOM-FR-OXWR): what it speaks, whether a spoken part offers it, and the spoken
 * phrases that take the offer. Pure: `./voiceReplies.ts` holds the offer.
 */
import { spokenPart, withoutSpokenTags } from "../text/spokenPart";
import { speakableText } from "./speakableText";

/** The words of one language, keyed as `FILLER_PHRASES` is. */
interface OfferWords {
  /**
   * The words for `read` in an offer. A `*` ends the start of a word. It stands
   * only where no word of another language starts so: `lea*` would take `leave`.
   */
  read: readonly string[];
  /** The phrases that take an offer, each as a whole utterance. */
  take: readonly string[];
}

/**
 * VOM-FR-OXWR: one row for each language that has filler phrases. A row holds
 * only phrases that say yes, or that name the reading, and nothing that can
 * also start a message.
 */
export const OFFER_WORDS: Readonly<Record<string, OfferWords>> = {
  english: {
    read: ["read", "reading"],
    take: [
      "yes", "yes please", "yeah", "yep", "sure", "please do", "go ahead", "read it", "read them",
      "read all", "read it all", "read all of it", "read all of them", "read the rest", "read everything",
      "yes read it", "yes read them", "yes read all of it", "please read it", "read it please",
      "read it to me", "read it out", "read it aloud",
    ],
  },
  spanish: {
    read: ["lea", "leo", "leer", "leerlo", "leerla", "leerlos", "leerlas", "leértelo", "leérselo", "leamos"],
    take: ["sí", "sí por favor", "claro", "adelante", "léelo", "léelos", "léelo todo", "lee todo", "sí léelo", "sí léelo todo"],
  },
  french: {
    read: ["lis", "lire", "lise", "lisions", "relire"],
    take: ["oui", "oui s'il te plaît", "oui s'il vous plaît", "d'accord", "vas-y", "allez-y", "lis-le", "lisez-le", "lis tout", "lisez tout", "oui lis tout", "oui lisez tout"],
  },
  german: {
    read: ["lese", "lesen", "vorlese", "vorlesen", "vorzulesen", "vorgelesen"],
    take: ["ja", "ja bitte", "gerne", "klar", "lies es", "lies es vor", "lies alles", "lies alles vor", "alles vorlesen", "ja lies es vor", "ja lies alles vor", "bitte vorlesen"],
  },
  italian: {
    read: ["legga", "leggo", "leggere", "leggerlo", "leggerla", "leggerli", "leggerle", "leggiamo"],
    take: ["sì", "sì grazie", "sì per favore", "certo", "vai", "leggilo", "leggili", "leggi tutto", "leggilo tutto", "sì leggi tutto", "sì leggilo"],
  },
  portuguese: {
    read: ["leia", "leio", "ler"],
    take: ["sim", "sim por favor", "claro", "pode ler", "leia", "leia tudo", "lê tudo", "sim leia", "sim leia tudo"],
  },
  russian: {
    read: ["чита*", "прочит*", "прочт*", "зачит*"],
    take: ["да", "да пожалуйста", "давай", "давайте", "прочитай", "прочитайте", "читай", "читайте", "прочитай всё", "прочитайте всё", "читай всё", "да прочитай", "да прочитай всё", "да читай"],
  },
  ukrainian: {
    read: ["чита*", "прочит*", "прочт*", "зачит*"],
    take: ["так", "так будь ласка", "давай", "давайте", "прочитай", "прочитайте", "читай", "читайте", "прочитай все", "прочитайте все", "читай все", "так прочитай", "так прочитай все", "так читай"],
  },
  polish: {
    read: ["czyta*", "przeczyta*", "odczyta*"],
    take: ["tak", "tak proszę", "jasne", "przeczytaj", "przeczytaj to", "przeczytaj wszystko", "czytaj", "czytaj wszystko", "tak przeczytaj", "tak przeczytaj wszystko"],
  },
  dutch: {
    read: ["lees", "lezen", "voorlees", "voorlezen"],
    take: ["ja", "ja graag", "ja alsjeblieft", "graag", "lees het", "lees het voor", "lees alles", "lees alles voor", "ja lees het voor", "ja lees alles voor"],
  },
  turkish: {
    read: ["oku", "okuy*", "okum*", "okun*"],
    take: ["evet", "evet lütfen", "tabii", "oku", "hepsini oku", "tamamını oku", "evet oku", "evet hepsini oku"],
  },
  arabic: {
    read: ["أقرأ*", "اقرأ*", "نقرأ*", "تقرأ*", "قراءة"],
    take: ["نعم", "نعم من فضلك", "أجل", "اقرأ", "اقرأه", "اقرأها", "اقرأ كل شيء", "اقرأ الكل", "نعم اقرأ", "نعم اقرأ كل شيء"],
  },
  hindi: {
    read: ["पढ़*"],
    take: ["हाँ", "हां", "जी हाँ", "जी हां", "हाँ कृपया", "पढ़ो", "पढ़िए", "सब पढ़ो", "सब पढ़िए", "पूरा पढ़िए", "हाँ पढ़िए"],
  },
  chinese: {
    read: ["读", "念", "讀", "唸"],
    take: ["是", "是的", "好", "好的", "可以", "读吧", "念吧", "读一下", "念一下", "全部读", "全部读出来", "全部念出来", "都读出来", "好的读吧"],
  },
  japanese: {
    read: ["読"],
    take: ["はい", "はいお願いします", "お願いします", "うん", "読んで", "読んでください", "全部読んで", "全部読んでください", "はい読んで", "はい読んでください"],
  },
  korean: {
    read: ["읽"],
    take: ["네", "예", "응", "네 부탁해요", "읽어", "읽어 줘", "읽어 주세요", "다 읽어 줘", "다 읽어 주세요", "전부 읽어 줘", "전부 읽어 주세요", "네 읽어 주세요"],
  },
};

/** The text as its words alone: lower case, one space, and no punctuation. */
function words(text: string): string {
  return text
    .normalize("NFKC")
    .toLowerCase()
    .replace(/[^\p{L}\p{M}\p{N}]+/gu, " ")
    .trim();
}

/** Scripts where a space between two words says nothing sure, so a word stands anywhere. */
const UNSPACED = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}]/u;

/** The words of a phrase as the list is compared by. */
const phrase = (text: string) => {
  const plain = words(text);
  return UNSPACED.test(plain) ? plain.replace(/ /g, "") : plain;
};

const TAKE = new Set(Object.values(OFFER_WORDS).flatMap((language) => language.take.map(phrase)));
const READ = Object.values(OFFER_WORDS)
  .flatMap((language) => language.read)
  .map((word) => ({ stem: words(word), start: word.endsWith("*") }));

/** VOM-FR-OXWR: the whole utterance is one phrase of the list, in any of its languages. */
export function takesReadOffer(utterance: string): boolean {
  return TAKE.has(phrase(utterance));
}

/**
 * VOM-FR-OXWR: the spoken part ends with an offer to read more
 * (`CVL-conversation-loop.md` CVL-FR-HREC): its last sentence is a question that
 * holds a word for `read`. Another question, such as `Do you want me to apply
 * both?`, is no offer, so a `yes` to it is a message.
 */
export function endsWithReadOffer(spoken: string): boolean {
  const last = /([^.!?。！？؟\n]+)[?？؟]["'”’»)\s]*$/u.exec(spoken.trim());
  if (last === null) return false;
  const question = words(last[1]);
  const each = question.split(" ");
  return READ.some(({ stem, start }) => {
    if (UNSPACED.test(stem)) return question.includes(stem);
    return each.some((word) => (start ? word.startsWith(stem) : word === stem));
  });
}

/**
 * VOM-FR-VKVC, VOM-FR-TRWN: the whole visible text of a comment as speech, or
 * null where the comment holds no more text than its spoken part.
 */
export function fullReadingOf(body: string): string | null {
  const text = speakableText(withoutSpokenTags(body));
  if (text === "") return null;
  return words(text) === words(speakableText(spokenPart(body) ?? "")) ? null : text;
}
