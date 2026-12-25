/**
 * The names of the places of the vendors, where they are known (RXU-FR-CZUL).
 * The vendors give the codes alone.
 */
import type { ServerType } from "../../types/compute";

const PLACES: Record<string, string> = {
  fsn1: "Falkenstein",
  nbg1: "Nuremberg",
  hel1: "Helsinki",
  ash: "Ashburn, Virginia",
  hil: "Hillsboro, Oregon",
  sin: "Singapore",
};

const AWS_PLACES: Record<string, string> = {
  "us-east-1": "N. Virginia",
  "us-east-2": "Ohio",
  "us-west-1": "N. California",
  "us-west-2": "Oregon",
  "ca-central-1": "Canada Central",
  "sa-east-1": "São Paulo",
  "eu-central-1": "Frankfurt",
  "eu-central-2": "Zurich",
  "eu-west-1": "Ireland",
  "eu-west-2": "London",
  "eu-west-3": "Paris",
  "eu-north-1": "Stockholm",
  "eu-south-1": "Milan",
  "eu-south-2": "Spain",
  "ap-south-1": "Mumbai",
  "ap-southeast-1": "Singapore",
  "ap-southeast-2": "Sydney",
  "ap-northeast-1": "Tokyo",
  "ap-northeast-2": "Seoul",
  "ap-northeast-3": "Osaka",
  "ap-east-1": "Hong Kong",
  "me-central-1": "UAE",
  "me-south-1": "Bahrain",
  "il-central-1": "Tel Aviv",
  "af-south-1": "Cape Town",
};

type Place = readonly [value: string, text: string];

export const placeName = (code: string): string => PLACES[code] ?? AWS_PLACES[code] ?? code;

const listed = (code: string): Place => [
  code,
  placeName(code) === code ? code : `${placeName(code)} (${code})`,
];

/** The regions that the AWS field suggests. It accepts another one too. */
export const AWS_REGIONS: readonly Place[] = Object.keys(AWS_PLACES).map(listed);

/** The locations that a vendor offers a type in, and the chosen one always. */
export function locationsOf(types: readonly ServerType[], chosen: string): Place[] {
  const codes = types.flatMap((type) => type.locations.map((entry) => entry.name));
  return [...new Set([...(chosen ? [chosen] : []), ...codes])].sort().map(listed);
}
