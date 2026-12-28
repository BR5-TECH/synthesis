/** The model of the settings page: the catalog of the application with the texts of the site. */
import { SETTINGS_TOPICS } from "../../../src/settingsCatalog.ts";
import { SETTING_TEXTS } from "./settingTexts.mjs";
import { settingsModel } from "./settingsModel.mjs";

export const settingsPage = () => settingsModel(SETTINGS_TOPICS, SETTING_TEXTS);
