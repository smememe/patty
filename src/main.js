import {
  DEFAULT_INSTANCES, buildIndex, matchNote, portMatches, firstNote, learnInstance, newInstance, relearned, unknownPlugged, askKey, metKey, connectedKeys, shouldAsk, pluggedSince, stillAsked, isOtherControl, connectedInstances, everConnected, pickDefaultInstance, pickDefaultControl, controlsForList, hasVentBetween, controlNotes, shouldRemindPermission,
} from './js/devices.js';
import {
  MASTER, isMaster, SCREEN_RIM, renderLayout, turnMaster, isHexColor, resolveHighlightStyle,
  resolveHighlightRange, adjustHighlightRange, remapHighlightRangeForTrim, utf16ToCodePointOffset,
} from './js/render.js';
import { deviceThemesForLayout, resolveDeviceTheme } from './js/device-themes.js';
import { ICON_GROUPS, ICONS } from './js/icon-data.js';
import { searchIcons } from './js/icon-search.js';
import { isMacosPlatform, setIsJisKeyboard, setIsMacos, isImeKey } from './js/keys.js';
import { createUnsavedEdits } from './js/unsaved-edits.js';
import { updateWindow } from './js/update-window.js';
import { actionBody, actionText, actionToSave, blankMusic, blankAction, bare, cancelCountdown, createBindingMutationGuard, createBindingSaveQueue, createMacrosOnTheWay, draftSaved, endFreshSteps, forElsewhere, forgetPutRight, ICON_CLOSE, iconButton, isBindingEmpty, isKnobKey, knobVolume, LONG_FIELDS, markPasted, openName, runningMacro, sameAction, sameGroup, savedForm, setHome, typeChips, unfinished, untitledIcon } from './js/actions-ui.js';
import {
  PAPER_SIZES, DEFAULT_PAPER_SIZE, pickedDevices, SCREEN_BODY_COLOR, THEME_BODY_COLOR_PREFIX, resolveOrientation, paperDimensions, paperPixels, buildPageRule,
  deviceExportPixels, printDisplayEntry, buildExportFilenames, sanitizeFilePart,
  cheatsheetTheme, resolveCheatsheetBodyColor, buildCheatsheetPageSvg,
  buildCheatsheetDeviceSvg, buildCheatsheetPages, renderPageSvgToPngBase64, waitForEmbeddedImages,
} from './js/cheatsheet.js';
import {
  SEAL_PAPER_SIZES, DEFAULT_SEAL_PAPER, SEAL_SHAPES, DEFAULT_SEAL_SHAPE,
  supportsSeals, sealPaperDimensions, sealPaperPixels, buildSealPageRule,
  layoutSealPages, buildSealExportFilenames, buildSealPageSvg, buildSealPages,
} from './js/seals.js';
import { watchModals } from './js/modal-focus.js';
import { openFirstDevice, withColors } from './js/first-device.js';
import { copyProfileBindings, copySources, findProfileForApp, menuPasteRefusal, usesMenu } from './js/profile-source.js';
import { readVolume, soundPlayer } from './js/sounds.js';
import { firmwareNotice, staysClosed } from './js/firmware-notice.js';
import { blockBrowserKeys } from './js/browser-keys.js';
import { changedSlots, createUndo, dropsAction, typesText, undoKey } from './js/undo.js';
import { FLOAT_LONG_EDGE_PX, createFloatSync, floatBinding, floatHits, floatScreen, floatShows } from './js/float.js';
import { stepper } from './js/stepper.js';
import { fitsLongPress, hasLongPress, hasSide, sideToTake, REFUSAL_HOLD_MS, SIDE_HOLD_MS, SIDE_SETTLE_MS, sideRefusal, swapSides, withLongPress } from './js/long-drop.js';
import { MASTER_FIRST, MASTER_NONE, masterEditor, masterSets } from './js/master.js';
import { inPreset, ownerOfKey, presetFields, usedPreset } from './js/preset.js';
import { lang, tr } from './js/i18n.js';
import { inOrder } from './js/language.js';
/** What runs the screen: told when a profile changes, which it otherwise sees at the next minute. */

const tauri = window.__TAURI__;
const LAYOUT_IDS = ['fm1', 'smc-pad-pocket'];
const LOG_MAX = 60;
const KNOB_FLASH_MS = 180;
const KIND_NAMES = { button: tr('ボタン'), knob: tr('ノブ'), key: tr('鍵盤'), pad: tr('パッド') };

// ---------- backend (Tauri, or an in-memory stand-in when the page is opened in a browser) ----------

function applyBindingBatch(config, updates, profileId = 'common') {
  const profile = config.profiles.find(p => p.id === profileId);
  if (!profile) throw new Error(tr('プロファイルが見つかりません'));
  const batch = structuredClone(updates);
  const bindings = { ...profile.bindings, ...batch };
  for (const [key, binding] of Object.entries(batch)) {
    if (isBindingEmpty(binding)) delete bindings[key];
  }
  profile.bindings = bindings;
  return structuredClone(config);
}

const backend = tauri ? {
  getConfig: () => tauri.core.invoke('get_config'),
  setBinding: (key, binding, profile) => tauri.core.invoke('set_binding', { profile, key, binding }),
  setBindings: (updates, profile) => tauri.core.invoke('set_bindings', { profile, updates }),
  setProfiles: profiles => tauri.core.invoke('set_profiles', { profiles }),
  setDevices: devices => tauri.core.invoke('set_devices', { devices }),
  getAppSettings: () => tauri.core.invoke('get_app_settings'),
  setLanguage: language => tauri.core.invoke('set_language', { language }),
  setAutostart: on => tauri.core.invoke('set_autostart', { on }),
  setShowInDock: on => tauri.core.invoke('set_show_in_dock', { on }),
  showAbout: () => tauri.core.invoke('show_about'),
  openHelp: () => tauri.core.invoke('open_help'),
  setWipAccountName: name => tauri.core.invoke('set_wip_account_name', { name }),
  setMasterSwitch: what => tauri.core.invoke('set_master_switch', { what }),
  setLongPressMs: ms => tauri.core.invoke('set_long_press_ms', { ms }),
  checkUpdate: () => tauri.core.invoke('check_update'),
  openReleaseUrl: url => tauri.core.invoke('open_release_url', { url }),
  startUpdate: (attempt, version) => tauri.core.invoke('start_update', { attempt, version }),
  cancelUpdate: attempt => tauri.core.invoke('cancel_update', { attempt }),
  wipPictureKept: () => tauri.core.invoke('wip_picture_kept'),
  installUpdate: attempt => tauri.core.invoke('install_update', { attempt }),
  accessibility: prompt => tauri.core.invoke('accessibility', { prompt }),
  ports: () => tauri.core.invoke('midi_ports'),
  mousePosition: () => tauri.core.invoke('mouse_position'),
  showMain: () => tauri.core.invoke('show_main'),
  tryAction: (action, delayMs, opts = {}) => {
    // These open without the permission.
    if (!['memo', 'wip', 'open', 'url', 'sound'].includes(action.type)) remindPermissionIfNeeded();
    return tauri.core.invoke('try_action', {
      action,
      delayMs,
      isCommon: !!opts.isCommon,
      profileApp: opts.profileApp ?? null,
    });
  },
  pickPath: folder => tauri.core.invoke('pick_path', { folder }),
  pickApp: () => tauri.core.invoke('pick_app'),
  exportConfig: () => tauri.core.invoke('export_config', { preferences: transferPreferences() }),
  pickImportConfig: () => tauri.core.invoke('pick_import_config'),
  importConfig: () => tauri.core.invoke('import_config', { preferences: transferPreferences() }),
  runningApps: () => tauri.core.invoke('running_apps'),
  appMenus: pid => tauri.core.invoke('app_menus', { pid }),
  appIcon: name => tauri.core.invoke('app_icon', { name }),
  searchMusic: query => tauri.core.invoke('search_music', { query }),
  currentMusic: service => tauri.core.invoke('current_music', { service }),
  pauseMusic: service => tauri.core.invoke('pause_music', { service }),
  floatState: () => tauri.core.invoke('float_state'),
  setFloatDevice: (device, on, profile) => tauri.core.invoke('set_float_device', { device, on, profile }),
  showOpenProfile: profile => tauri.core.invoke('show_open_profile', { profile }),
  setFloatDevices: (devices, profiles) => tauri.core.invoke('set_float_devices', { devices, profiles }),
  setFloatImage: (device, profile, pngBase64, hits, screen, drawnAs) => tauri.core.invoke('set_float_image', { device, profile, pngBase64, hits, screen, drawnAs }),
  getIconImages: ids => tauri.core.invoke('get_icon_images', { ids }),
  saveAppIconImage: target => tauri.core.invoke('save_app_icon_image', { target }),
  pickIconImageFile: () => tauri.core.invoke('pick_icon_image_file'),
  pickAppIconImage: () => tauri.core.invoke('pick_app_icon_image'),
  printWindow: ({ widthMm, heightMm, landscape }) =>
    tauri.core.invoke('print_window', { widthMm, heightMm, landscape }),
  exportCheatsheetPngs: (files, namePrefix, dialogTitle) =>
    tauri.core.invoke('export_cheatsheet_pngs', { files, namePrefix, dialogTitle }),
} : (() => {
  const MOCK_ICONS = {
    'CLIP STUDIO PAINT': 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAAABGdBTUEAALGPC/xhBQAAACBjSFJNAAB6JgAAgIQAAPoAAACA6AAAdTAAAOpgAAA6mAAAF3CculE8AAAAeGVYSWZNTQAqAAAACAAEARoABQAAAAEAAAA+ARsABQAAAAEAAABGASgAAwAAAAEAAgAAh2kABAAAAAEAAABOAAAAAAAAAJAAAAABAAAAkAAAAAEAA6ABAAMAAAABAAEAAKACAAQAAAABAAAAIKADAAQAAAABAAAAIAAAAAB+C9pSAAAACXBIWXMAABYlAAAWJQFJUiTwAAABzWlUWHRYTUw6Y29tLmFkb2JlLnhtcAAAAAAAPHg6eG1wbWV0YSB4bWxuczp4PSJhZG9iZTpuczptZXRhLyIgeDp4bXB0az0iWE1QIENvcmUgNi4wLjAiPgogICA8cmRmOlJERiB4bWxuczpyZGY9Imh0dHA6Ly93d3cudzMub3JnLzE5OTkvMDIvMjItcmRmLXN5bnRheC1ucyMiPgogICAgICA8cmRmOkRlc2NyaXB0aW9uIHJkZjphYm91dD0iIgogICAgICAgICAgICB4bWxuczpleGlmPSJodHRwOi8vbnMuYWRvYmUuY29tL2V4aWYvMS4wLyI+CiAgICAgICAgIDxleGlmOkNvbG9yU3BhY2U+MTwvZXhpZjpDb2xvclNwYWNlPgogICAgICAgICA8ZXhpZjpQaXhlbFhEaW1lbnNpb24+MTAyNDwvZXhpZjpQaXhlbFhEaW1lbnNpb24+CiAgICAgICAgIDxleGlmOlBpeGVsWURpbWVuc2lvbj4xMDI0PC9leGlmOlBpeGVsWURpbWVuc2lvbj4KICAgICAgPC9yZGY6RGVzY3JpcHRpb24+CiAgIDwvcmRmOlJERj4KPC94OnhtcG1ldGE+CsHtO6kAAAcfSURBVFgJ7Vfbb1xHGf+d+2Vv2bXX60ux4yROAUVK0kqEEIyiPFWoaitB84TEEy88IUXihQfEKxLPSBX8CVRqi6qgKkhQCinGsUwhCTLItPVlnbV99nb23Gf4vmOv63XSFlVCvHSkObNnzsz8ft91vgU+b/9nDSifhL/25pvW+OLiFVXTLqpSVnitqqpQT2ziuZNNStlJkmS12Wy+u7CwEJ38/qnvTc97wfP95W4YypRO+6yNSCz7vv/CpwIeX7C9t3fLC4KslyTSGwxkNwikH0UyiGMZp6lMs0xK8d9TEkJkg8Hg1nGM4e/HTNDc33/etO3X6HwVQkAj9XJXFSUfDdWARrvbooeH8TbWkgECmqlrRTxtjOGMWYCt8orRRnRFEAQvFgqFXx//MkJgfX3dtiqVu7brXkzj+AiUCeiKldv+UfZPvBP+Fm8FD/DXxMBuNkWOUUdNPYVZbRIXzBnccMdw1TWJyMjxSNN0dWNj46vz8/PhkMTIiq39/UXNMH4vSXKFJVZIegKWiNDKlgnwVbyX3MNmpsITM/DkPPrKPKA0UNUqaChjGKNeUss4Y1h4rgBMGh85KGkBURR9w3Gct4cE9OGPfBTismVZCAYDKCRvIhI8yu5gU7yBLbmCfRHQMlbxKZhErJaUcLpXQjHRoVtEtmyjYBdRVS3ap+AXe8B3Twl8wT4gwUJRv0yHPJmAUJQ81CTBJ2mIR8krCMQd2JqBcbUKSWMgFFTCSZzrX8G54EuYQInMA8T9FP3+PnZrJrarDsIUaEYKXnkE/GhGHJiDCJAWcoyh4CMaoFiXzDKMUhj+bVSt+5hQ5hAjg4U+4mAGpd4VjMeXMeE0UHrKgVOwoGka4jAhAgNM9jqQewo23BmkAvi7L3HXEbheP3JMOQTncYQAhRgSr42d5ha+mC5Br5eh2y66kYHN3YuoiwWU3RqKDQuua1EoqNheShGLFGeuFTEx7qBtGHja87DqVxEJIuineLiZ4fo4mYGEO9lGCAz6fQgKoSiiwEpSONs+tCkXe/1ZKMZXUKsYcAnAbhLRe33s3JdodiR24wyt92Pc+H4D5VIJaRziVKuPD6QJt0emaceIyE8s8yOHHBIZIcCTCoVOLDV0szpKrR2I9wNMaG0o5TFoW9Mo/S2E8u8COmkFlmrDpUMdioosEpQ2BEwi6Do24rbInTjpJqBciiwjezyhjRLgpEP2NHQD/wovYBJr0DY8qLs9THdfBaKzxPA8Mus0XC1DIZPouQKNSwKnb3C4Sgpbskyo4uGH5MjFBL12Cq0m6cwnoNPUiE5UXYdhmiiQfX1zDn8p3EBULANpBiTsOzEgyTxpgKgSoXvVh3EzwMw3DVTqJgyVzNGN8cs/KNjpqoj9DJ1OhvNTCnRm9oQ2wksnDRwQcDlcsK9ewttnG5gpP8BYy4MeuAgNG7vTNvyzGtyqhYZbQMl14PVVvL6U4PZ7AptdDXYDGHQznK1kuHrOoIhQiODjDEYI5BogG1q2fWAK+t23LXxYmcEH80mu3pwg2Xiy4MAyTKzvSNxZjfGnNQVeqMO2FJhVHWFMptEifO+aRKVokHEONHDSE0YI6IcmMOgeYF/gd4fI0JUKkWX5EYZO8SwV/PG+hzfudrG6btJrFeViCabtIDUN2ifxbG2Am5cSnJ8ukd8QAdIoN3bU422UAEnMoDqNDMiFBhNhz5b0TshoeT5+8PN3cG+tB4NuwGqhBtdK4asCJYr1ZxcGuDYb4MvTWh6SGpmMI4su8Bz3EwnQrafolCwY9MhlaCNfTpQi+TaDpQlUbMoD/g5Uy6Mk1UJ1aoCXvl7A4oU25moaHMeFZVEnh2Yh6GrPwflJ8h8dzZMjGiDgDidMKsFylSnH1MUq5FhOshTfuT6LPy+voL3XoQRDabu0hZtfewaVcoW0Z8GkMNY0lSQ/BD8kwDokG3R4GLYRv6SiYyWhxXndRxLzvcCNwYdS0Cyeqlfw7WuzQOsfgPcAK2/9Crd/8ztUq7UDqQmcG6s777SfzxhEEZtyJf94+Bgh0Gk2l7hosMgPuLHKeOPxzj6iajqeW7yMC2eqwPZ9irdNSih0/VH9kKuZ9rDNuTNxJqGTOeI4Xu10Okv54YePEXvwXMv3n6ea4LUoy9QoDPMI4OoopUhgH+Ae0ny318Pm1haW776LublZfOvll1EsUAVyqLXjIHlEaZpIBoMX67Xax5dkw0073e4t3bZ/mgmh+gTEYZgTOCTBTslAfLDlOBT7FjiJsXZyAiQ1jywdFzi0XkRB8MOpsbGfDTGG42MaGH7gslzq+o8J/BkuSFlyBmYwl0AZnKrjvOc+QwTYZ9gEZLP8mJhsTgD3sjT9yWS1+vrw7OPjxxLgRWtraxYVqVcI+GKSphWXkhLnBE4lbFdu+TPPEfnr0YMiqUPfVv3d3c/2x+TopM9//I818B9vbaIGyntUPwAAAABJRU5ErkJggg==',
    'Adobe Photoshop 2026': 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAAABGdBTUEAALGPC/xhBQAAACBjSFJNAAB6JgAAgIQAAPoAAACA6AAAdTAAAOpgAAA6mAAAF3CculE8AAAAeGVYSWZNTQAqAAAACAAEARoABQAAAAEAAAA+ARsABQAAAAEAAABGASgAAwAAAAEAAgAAh2kABAAAAAEAAABOAAAAAAAAAJAAAAABAAAAkAAAAAEAA6ABAAMAAAABAAEAAKACAAQAAAABAAAAIKADAAQAAAABAAAAIAAAAAB+C9pSAAAACXBIWXMAABYlAAAWJQFJUiTwAAABzWlUWHRYTUw6Y29tLmFkb2JlLnhtcAAAAAAAPHg6eG1wbWV0YSB4bWxuczp4PSJhZG9iZTpuczptZXRhLyIgeDp4bXB0az0iWE1QIENvcmUgNi4wLjAiPgogICA8cmRmOlJERiB4bWxuczpyZGY9Imh0dHA6Ly93d3cudzMub3JnLzE5OTkvMDIvMjItcmRmLXN5bnRheC1ucyMiPgogICAgICA8cmRmOkRlc2NyaXB0aW9uIHJkZjphYm91dD0iIgogICAgICAgICAgICB4bWxuczpleGlmPSJodHRwOi8vbnMuYWRvYmUuY29tL2V4aWYvMS4wLyI+CiAgICAgICAgIDxleGlmOkNvbG9yU3BhY2U+MTwvZXhpZjpDb2xvclNwYWNlPgogICAgICAgICA8ZXhpZjpQaXhlbFhEaW1lbnNpb24+MTAyNDwvZXhpZjpQaXhlbFhEaW1lbnNpb24+CiAgICAgICAgIDxleGlmOlBpeGVsWURpbWVuc2lvbj4xMDI0PC9leGlmOlBpeGVsWURpbWVuc2lvbj4KICAgICAgPC9yZGY6RGVzY3JpcHRpb24+CiAgIDwvcmRmOlJERj4KPC94OnhtcG1ldGE+CsHtO6kAAASGSURBVFgJ7VZNbxtFGH5m118J2K1DKaFRaiMClWgboapKChJVDxz4lji0XPgFRUA5oCLxdUCcOIGECELiRi8ghAQorSqhSgWp0FYVEU0JTUNxQhLXaRJjO7Z3vTs8s7blWX+EEFnqpaOsd2bnnfd55n3eeSfA7XaLIyA64x8KIFncDyl306YPLoI1WwFDtl/nCkkb9QAGbP4u85nEX84F4KIat7T2jhIjj0CKD+jrUQijvU2Lqw4fJPkInIOsvI7UxR+brVqdD4wegCnHCbwV0m2239xYGFwns5DO00hd+El3omYabWgoDMP9sKvgyru3EbGFofgIyUORBqBSSm9rW/dDiJGu7Vz37ZEw9sHJjuif/QRMuZe71+e72xdUXJrDutOAPmCI+vxjJpBtcVE1sRtzKrFINBDiuzWNGnbteu5d+lc/AQl6rDWCGqEe9D/1MgK9d2qqSDhrWazNTeKfqZ/hlvKAWT+h9cXrvIUw9Vk/ASG1+EsI7nDb6PMIxWsE9M3ygBRSU7h+4l2U5v+oklCRcit8OKkiY9Cd4YfQwVVfA2yeUmMJ1y7BpQrqsbMF2Kv56pg4dyR3IXHkHRjBHqBiQzASvclhbHn4ccR2P4bw3Uny0Fm3YqxPr25PH5IA1z5/DVb6Tzo/iMHDb5AIAXc+hPA993lSJF98j+M9JKQWAE6xhKtjL6Ewc4n50l6m/4hAnYF6S1irC7CXUli+dBJOIedFWeWi2RPFjmePIfrAXpoJlDM3aLsKszcCI9zrrdU96f2NRUCtIFLswQOwtyW8CASiLJRKcstChUnZ038/5SI+f+ZPjSF/9TwijEz55iyF9uWdjo+NEVCnzgwg8cKb7PDPk4R+w8DNX06hlPqNp+IKegcHySCIxOG3ULoxw7nvkJvmPbRObfkfElSBPXClbzmP9A9fYu4b3lkkN/vV+0if+dqLhhE00LNjCDuPHMPAM6/QuO1F6EViYxFQO3YqmP3+E1SyaThWEcWFaViZFMFNCNaLKOVZOPkpFsfHEN/3BAaee5XymIju4oXKPFBJrKLX3PwEpOh8/bGWr/x6GvbCtWpGc9deJWQiSJ77e588imAsjrXU71XNWVJUyanklwnOM9xBBj+BZnqkbASZyao+yhDfvMjUo8D1RhKqIoYSCYTjvMsokbp77GwWi6c/owQsGqpst2lNnlwurTWKrYrQ/PjHMCMMoeNwNyvcXVPaeEnh4voXbzPco4hsT3gV1Fr+G6sTZ1BOz3QEV0h+AkI4dXwlmKyUsXT2BLdT48VotA0lSZRZH8qLlMf7j6wmdl2mhlPlS8NoJgDJLeqNjhToRpo666HO573hQqw2+gyoPoDrTGrXnm+qKwMVSbc8qfvyE7Dmz1PsibZh1ldtpq9OgXQuw7LP6cv9BDKZPCql4zQsdJWEB+4WYReOY2kqpxNoFS2fmUYkNsF7fJgktntEVKZv9lFosjIJa+0o0le+1cFVv01tqpnEYn2I9B+EGd7DL3EY/v9kaladX66X7SusAZdRnDuLXG6ps/HtmVsYgX8BrHqcke/MNoEAAAAASUVORK5CYII=',
    'Finder': 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAAABGdBTUEAALGPC/xhBQAAACBjSFJNAAB6JgAAgIQAAPoAAACA6AAAdTAAAOpgAAA6mAAAF3CculE8AAAAeGVYSWZNTQAqAAAACAAEARoABQAAAAEAAAA+ARsABQAAAAEAAABGASgAAwAAAAEAAgAAh2kABAAAAAEAAABOAAAAAAAAAJAAAAABAAAAkAAAAAEAA6ABAAMAAAABAAEAAKACAAQAAAABAAAAIKADAAQAAAABAAAAIAAAAAB+C9pSAAAACXBIWXMAABYlAAAWJQFJUiTwAAABnWlUWHRYTUw6Y29tLmFkb2JlLnhtcAAAAAAAPHg6eG1wbWV0YSB4bWxuczp4PSJhZG9iZTpuczptZXRhLyIgeDp4bXB0az0iWE1QIENvcmUgNi4wLjAiPgogICA8cmRmOlJERiB4bWxuczpyZGY9Imh0dHA6Ly93d3cudzMub3JnLzE5OTkvMDIvMjItcmRmLXN5bnRheC1ucyMiPgogICAgICA8cmRmOkRlc2NyaXB0aW9uIHJkZjphYm91dD0iIgogICAgICAgICAgICB4bWxuczpleGlmPSJodHRwOi8vbnMuYWRvYmUuY29tL2V4aWYvMS4wLyI+CiAgICAgICAgIDxleGlmOlBpeGVsWERpbWVuc2lvbj4yNTY8L2V4aWY6UGl4ZWxYRGltZW5zaW9uPgogICAgICAgICA8ZXhpZjpQaXhlbFlEaW1lbnNpb24+MjU2PC9leGlmOlBpeGVsWURpbWVuc2lvbj4KICAgICAgPC9yZGY6RGVzY3JpcHRpb24+CiAgIDwvcmRmOlJERj4KPC94OnhtcG1ldGE+Cl6wHhsAAAXpSURBVFgJ7VdNbFRVFD7vvZnXYYbOjHQsFAyRQOSnKmjBYCRC0iILgi4IJCxdkUajLtSFceGCuHCpbFwYf1j4B6ZKFEWbSDSRKC2C1qagmAoRqZ0ype30zZv34/fdmTfz3sxUlmw4yXn33PvOPec755573ozIbbrFGdAW8j8y8pH5TKa3Z8qJb7D8WK4sWpvjiO5gg+OBMdocwTZkDyNZyD6ffklcZ1K88m8yPjgk+/dTrYlaAuj7e2rbBSv9Wn5W32prmub5tFkhPxDCczpdiFzsiHmnpXTjRdm65PtGtSYAfeMT285aHcfhPCulRvWGOcBk4yIH7hRZijHARsDXkaIzcyKnb2CPCda9ghTze2RbZwREBMArx99MvrXmyVOXZ+Obb+ocNg3wJ90ij2chtCAm5tiUSP9FkbyOiVc+I+fe3i4HDxYDdS7X6LuVO3um5uI9MoOl8k0Y2elOiOyuOmf0jUzj+5aIvLEGYJENcWB7xc4eSDWKAJjyU922I5qqMFVt0FtoBMDeTCULLtXgvRUT1N4OkU2LIXiwbbZvgFSjCADHM3MeI1cWMYadN64hv7sQHakcck61ABDXbTBLYGOKiuQYKqZOsboIgLbXVnMaeeGKhjvom22VVRhdkURUaRELK+XqLWBBWZYtuq5JPI6qBHHNxCPDglEBwUeIIhlwHU1XKMORw1nbpXOS/OJwPTO40Y/g7JcAvoVwCYCswcl7H34un544pWS1jv0MXMeoBN+IFH40A3DsB85DKLUiKih/tdJxuB1O+5BIdpYSHAe9gdFMTF6XsutKiY7BOt7bAKaaFG1jHqYmAE1HAGel3HrRtiDfNABqx6FuQWHN4B27YQDAYWE+th3pj0kRh+/7muA0hE586Ab7aSOgCAAVPfNVdRQo+amc+ItzlXU43ITol+IKzkFXRcb0kuBk9drVCpBVtaEjLQZBMnKuRQ69Ao5bFTnMKZUaAFTeVp94t2MpVGCwBAD0HWRAaTDSEPEIYgjTq2aActh8JANMYeWqhCw0iAzgIWRAnT0mZRhmFiIgQns0HIEBHXUEsG9iz8IAkAGfIMIaIWMU6ejYRZGHlyObMHYfegHTi7prSQoA7Hm0CW7D7az1YSxFM9DqCBgyHATElL8zVOE70Fw+fkKEN96pAuB7XhQDll04JIAYxqAI2ZTCRPM1UjUQZICIIbf9dVZkHsjogGtkesFcB/MI5qHHorMw2phT/vWXP2Rm3lFyCfMagFAwsBKtSZefXzogCDKUzbGTkvnqBdEL+Uom+J4MRxpGAmAx0gmXZ4u2DHxwVAa/HJR5FApBkVURYjT/D4Bn4zShpCzRGuSZzc9LKb1OMieeluT5o6LPTleyAUNMBENgw5mZK8nPPw7Lu4cPy/SsJbv2HQBGU9CZFUC3atf0XLWNW0kNNaCzgVUAcCShv1oP9ovd9agsGntfMhdPoLHfJV56pSQzaTmJCihcn5b8xDUx4inp3tora9bfK4ZhCL6sqgZYeDPzsIVsmZ4e+ZkTAeAXrbyGKlENSXmvP7zObpnrOCRz01clNjUqsdkrYhcKSHOnZJbdI6s39UpH5zLc+ZjqES5TjQJkEfKG/P5PpSEtci2cZZ0iAIzi5KjjL/NxBCzk1tTeJQ4ZDhK4Bdt3ixTwA4ZnzJ9iNlMdEKxk8NUcuyZyflwk3e5L1pscDV5zjNyCxReODMWdEsoexBpoxXRAhsMbKIeRy3CCD6yJD06YFyG0LNr1FcT7+jcwBcBdCXt4+Z9HcInr1BRpqn+4r5y9/6jjGRkFoK7bJLEppXBkvevwaUY2wt2QV/PSvyLDAOgizFU5d3pjYmTvwLMbB8OGmgDwZeqpszvd9NpXXS/R4+k8xRBhxgW1iAedBk2oplXViSMradP3u9qtoVX62EufPffA1zWdqqDsNC5ynr17R7a869AWL9G5XjMSOR9/THRN1/jrxkBE/KiY4DhlrHGu1rFXxz8JQ/NLcd2aTHoTo8kfXv5pYODbQis/t9dueQb+A5XdruehB807AAAAAElFTkSuQmCC',
  };
  const params = new URLSearchParams(location.search);
  let mockTrusted = !params.has('untrusted');
  const config = {
    format: 'padkey-config', version: 1, longPressMs: 350, wipAccountName: '', devices: DEFAULT_INSTANCES.map(i => ({ ...i })),
    profiles: [
      { id: 'common', name: '共通プロファイル', bindings: {} },
    ],
  };
  let mockAutostart = false;
  return {
    getConfig: async () => ({ config: structuredClone(config), path: '(ブラウザ表示・保存されません)', problem: null, home: '/Users/name' }),
    setBinding: async (key, binding, profileId = 'common') => {
      const p = config.profiles.find(x => x.id === profileId) ?? config.profiles[0];
      const b = p.bindings;
      if (binding) b[key] = binding; else delete b[key];
      return structuredClone(config);
    },
    setBindings: async (updates, profileId) => applyBindingBatch(config, updates, profileId),
    setProfiles: async profiles => { config.profiles = profiles; return structuredClone(config); },
    setDevices: async devices => { config.devices = devices; return structuredClone(config); },
    getAppSettings: async () => ({ deviceUnits: true, autostart: mockAutostart, showInDock: !!config.showInDock, isMacos: true, isJisKeyboard: (await navigator.keyboard?.getLayoutMap?.())?.get('BracketLeft') === '@', version: '1.3.2', language: document.documentElement.lang, systemLanguage: navigator.language.startsWith('ja') ? 'ja' : 'en' }),
    setLanguage: async language => { location.search = `?lang=${language}`; },
    setAutostart: async on => { mockAutostart = !!on; return mockAutostart; },
    setShowInDock: async on => { config.showInDock = !!on; return structuredClone(config); },
    setWipAccountName: async name => { config.wipAccountName = name; return structuredClone(config); },
    setMasterSwitch: async what => { config.masterSwitch = what; return structuredClone(config); },
    setLongPressMs: async ms => { config.longPressMs = ms; return structuredClone(config); },
    checkUpdate: async () => ({ current: '1.3.2', latest: 'v1.3.2', hasUpdate: false, url: 'https://github.com/smememe/patty/releases' }),
    openReleaseUrl: async url => { window.open(url, '_blank', 'noopener'); },
    wipPictureKept: async () => false,
    accessibility: async prompt => { if (prompt) mockTrusted = true; return mockTrusted; },
    ports: async () => new URLSearchParams(location.search).getAll('plugged').map(name => ({ id: name, name })),
    mousePosition: async () => ({ x: 640, y: 400, display: { x: 0, y: 0, w: 1920, h: 1080 } }),
    showMain: async () => {},
    tryAction: async () => { remindPermissionIfNeeded(); throw new Error('ブラウザ表示では実行できません'); },
    pickPath: async folder => (folder ? '/Applications' : '/Applications/TextEdit.app'),
    pickApp: async () => 'Safari',
    runningApps: async () => [
      { pid: 101, name: 'CLIP STUDIO PAINT', icon: MOCK_ICONS['CLIP STUDIO PAINT'] },
      { pid: 102, name: 'Adobe Photoshop 2026', icon: MOCK_ICONS['Adobe Photoshop 2026'] },
      { pid: 103, name: 'Finder', icon: MOCK_ICONS['Finder'] },
    ],
    appIcon: async name => MOCK_ICONS[name] ?? null,
    searchMusic: async q => [
      { kind: 'playlist', id: '00000000000000B1', name: '原稿トーン用', artist: '' },
      { id: '00000000000000A1', name: 'ペン入れのうた', artist: 'サンプル' },
      { id: '00000000000000A2', name: 'トーンの夜 (とても長い曲名のリミックス版)', artist: 'サンプル・オーケストラ' },
    ].filter(s => s.name.includes(q)),
    currentMusic: async service => (service === 'spotify'
      ? { id: '0000000000000000000001', name: '締め切りブルース', artist: 'サンプル' }
      : { id: '00000000000000A1', name: 'ペン入れのうた', artist: 'サンプル' }),
    pauseMusic: async () => {},
    getIconImages: async () => ({}),
    saveAppIconImage: async target => {
      const dataUrl = MOCK_ICONS[target] ?? MOCK_ICONS[openName(target)] ?? Object.values(MOCK_ICONS)[0];
      return { id: '0123456789abcdef0123456789abcdef', dataUrl };
    },
    pickIconImageFile: async () => null,
    pickAppIconImage: async () => null,
    printWindow: async () => { window.print(); },
    exportCheatsheetPngs: async files => {
      for (const f of files) {
        const a = document.createElement('a');
        a.href = 'data:image/png;base64,' + f.pngBase64;
        a.download = f.filename;
        a.click();
      }
      return `${files.length}件の画像をダウンロードしました`;
    },
    appMenus: async pid => {
      if (pid === 103) {
        return [
          { title: 'ファイル', enabled: true, children: [
            { title: '新規 Finder ウインドウ', enabled: true, children: [] },
            { title: '新規フォルダ', enabled: true, children: [] },
            { title: '複製', enabled: false, children: [] },
          ] },
          { title: '表示', enabled: true, children: [
            { title: 'アイコン', enabled: true, children: [] },
            { title: 'リスト', enabled: true, children: [] },
          ] },
        ];
      }
      return [
        { title: 'ファイル', enabled: true, children: [
          { title: '新規…', enabled: true, children: [] },
          { title: '保存', enabled: true, children: [] },
          { title: '別名で保存…', enabled: true, children: [] },
          { title: '書き出し (単一レイヤー)', enabled: true, children: [
            { title: '.png (PNG)…', enabled: true, children: [] },
            { title: '.jpg (JPEG)…', enabled: true, children: [] },
          ] },
        ] },
        { title: '編集', enabled: true, children: [
          { title: '取り消し', enabled: true, children: [] },
          { title: 'やり直し', enabled: false, children: [] },
          { title: '変形', enabled: true, children: [
            { title: '拡大・縮小・回転…', enabled: true, children: [] },
            { title: '自由変形…', enabled: true, children: [] },
            { title: '左右反転', enabled: true, children: [] },
          ] },
        ] },
        { title: 'レイヤー', enabled: true, children: [
          { title: '新規レイヤー', enabled: true, children: [
            { title: 'ラスターレイヤー…', enabled: true, children: [] },
            { title: 'ベクターレイヤー…', enabled: true, children: [] },
            { title: 'トーン…', enabled: false, children: [] },
          ] },
          { title: 'レイヤーを複製', enabled: true, children: [] },
          { title: '下のレイヤーと結合', enabled: false, children: [] },
        ] },
      ];
    },
  };
})();

// ---------- state ----------

/** A saved list of ids, or null. */
function storedIds(key) {
  try {
    const raw = JSON.parse(localStorage.getItem(key));
    return Array.isArray(raw) ? raw.filter(x => typeof x === 'string') : null;
  } catch { return null; }
}

const state = {
  layouts: {},
  config: null,
  configPath: '',
  index: new Map(),
  ports: [],
  connected: new Set(),
  shownId: null, // the device on screen
  everConnected: false, // true once any device was plugged in; until then none is called missing
  userPicked: false, // true once the user chose a device with the switcher
  selectedControl: null,
  profile: 'common',
  learning: null, // layout id while waiting for "press Pad 1"
  learnRefused: null, // the note of a control that did not look like Pad 1
  unmatched: null, // {layout, portName, channel, note}
  stray: null, // id of the device whose unit sent a note that is not on its figure (F-01)
  relearn: null, // id of the device while waiting for its Pad 1, to learn its notes again
  deviceUnits: false, // ports say which unit they are: devices of one model are told apart by it
  trusted: true, // Accessibility permission (macOS)
  permDismissed: false, // true after the user dismissed the startup permission modal with "あとで"
  permReminded: false, // true once the modal was re-shown after "あとで" (at most once per launch)
  recording: null, // AbortController while a shortcut is being recorded
  drafts: new Map(), // `${bindingKey}|press` -> an action still being filled in (not saved yet)
  openLong: new Set(), // binding keys whose long-press section the user opened
  appIcons: new Map(), // appName -> icon data URL (`data:image/png;base64,...`)
  masterTurn: null, // how far the MASTER knob is turned, 0 to 127; null while that is not known
  iconImages: new Map(), // iconImage id -> `data:image/png;base64,...` (or null if missing)
  swapMode: false, // true while drag-to-swap mode is active on the device board
  clipboard: null, // { isKnob: boolean, data: object } copied from a control via right-click
  printMode: 'cheatsheet',
  printPaper: DEFAULT_PAPER_SIZE,
  sealPaper: DEFAULT_SEAL_PAPER,
  sealColor: 'color',
  sealShape: DEFAULT_SEAL_SHAPE,
  printDevices: storedIds('padkey.cheatsheet.devices.v1'), // device ids ticked in the print panel; null until one is ticked or unticked
  printBodyColors: (() => {
    try {
      const raw = JSON.parse(localStorage.getItem('padkey.cheatsheet.bodyColors.v1') || '{}');
      if (!raw || typeof raw !== 'object') return {};
      // Old versions saved a body colour (#RRGGBB) that is no longer offered: follow the screen instead.
      return Object.fromEntries(Object.entries(raw)
        .map(([id, v]) => [id, isHexColor(v) ? SCREEN_BODY_COLOR : v]));
    } catch { return {}; }
  })(),
  isMacos: isMacosPlatform(),
};

const $ = sel => document.querySelector(sel);
const isModelPort = (layout, name) => portMatches(layout, name);
const instances = () => state.config?.devices ?? [];
const shown = () => instances().find(i => i.id === state.shownId) ?? null;
const profiles = () => state.config?.profiles ?? [];
const profile = () => profiles().find(p => p.id === state.profile) ?? profiles()[0];
const isCommonProfile = () => state.profile === 'common';
/** The common profile applies everywhere, so it is shown under the computer's name; the stored name is left alone. */
const commonProfileLabel = () => tr('標準');
const profileLabel = p => (!p || p.id === 'common' ? commonProfileLabel() : p.name);
/** App profiles first; the common one stays in the background at the end. */
const profilesForDisplay = () => [...profiles().filter(p => p.id !== 'common'), ...profiles().filter(p => p.id === 'common')];
const computerIcon = (isMacos, ink = '#3D3118') => `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="${ink}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${isMacos ? '<path d="M5 6h14" stroke="#F2601F" stroke-linecap="butt"/><rect x="4" y="4" width="16" height="11" rx="1.5"/><path d="M2 19h20"/>' : '<path d="M4 5h16" stroke="#F2601F" stroke-linecap="butt"/><rect x="3" y="3" width="18" height="13" rx="1.5"/><path d="M12 16v5M8 21h8"/>'}</svg>`)}`;
const bindingOf = key => profile()?.bindings[key] ?? null;

/** What the keys of this device start with in the profile on screen. */
const ownerOf = inst => inPreset(inst.id, usedPreset(profile(), inst.id));

const resolveIconImage = id => (id ? (state.iconImages.get(id) ?? null) : null);

/** Text and decoration written on a control for a binding key. */
function displayText(key) {
  const b = bindingOf(key);
  if (!b) return null;
  // A title without an action is still shown, greyed out, so the owner sees it does nothing yet.
  const iconImage = resolveIconImage(b.iconImage);
  const tapMark = isKnobKey(key) ? null : untitledIcon(b.press, b.label, b.icon, iconImage);
  const tap = tapMark ? null : b.press ? (b.label || actionText(b.press)) : (b.label || null);
  const icon = !iconImage && b.icon ? b.icon : tapMark;
  const tapNoAction = !b.press && Boolean(b.label || icon || iconImage);
  const longIconImage = resolveIconImage(b.longIconImage);
  const longMark = untitledIcon(b.longPress, b.longLabel, b.longIcon, longIconImage);
  const long = longMark ? null : b.longPress ? (b.longLabel || actionText(b.longPress)) : (b.longLabel || null);
  const longIcon = !longIconImage && b.longIcon && Object.hasOwn(ICONS, b.longIcon) ? b.longIcon : longMark;
  const longNoAction = !b.longPress && Boolean(b.longLabel || longIcon || longIconImage);
  const hasTapLabel = Boolean(b.label);
  const hasLongLabel = Boolean(b.longLabel);
  const highlight = hasTapLabel ? (b.highlight ?? null) : null;
  const highlightStart = hasTapLabel && Number.isInteger(b.highlightStart) ? b.highlightStart : null;
  const highlightEnd = hasTapLabel && Number.isInteger(b.highlightEnd) ? b.highlightEnd : null;
  const longHighlight = hasLongLabel ? (b.longHighlight ?? null) : null;
  const longHighlightStart = hasLongLabel && Number.isInteger(b.longHighlightStart) ? b.longHighlightStart : null;
  const longHighlightEnd = hasLongLabel && Number.isInteger(b.longHighlightEnd) ? b.longHighlightEnd : null;
  if (!tap && !long && !icon && !iconImage && !longIcon && !longIconImage) return null;
  if (!long && !longIcon && !longIconImage && !icon && !iconImage && !tapNoAction && !highlight) return tap;
  return {
    tap, long, icon, iconImage, longIcon, longIconImage, tapNoAction, longNoAction,
    highlight, highlightStart, highlightEnd,
    longHighlight, longHighlightStart, longHighlightEnd,
  };
}

// ---------- menus and messages ----------

const NAME_HERE = '\0';
/** A Material 3 style menu under `anchor`. items: {label, icon (image URL) or iconSvg (markup), action, checked, disabled}, {label, children} (submenu to the right) or {divider}. `quoted` is a name that goes where the label has `NAME_HERE`. `small` is for the menu of a control that is small itself, `wide` for one with a long item. */
function openMenu(anchor, items, { small = false, wide = false } = {}) {
  stopRecording();
  const menu = $('#menu');
  if (!menu.hidden && menu.dataset.anchor === anchor.id) { closeMenu(); return; }
  const renderMenuEntry = it => {
    if (it.divider) { const d = document.createElement('div'); d.className = 'menu-divider'; return d; }
    if (it.colorSwatches) {
      const row = document.createElement('div');
      row.className = 'menu-color-row';
      row.setAttribute('role', 'group');
      for (const sw of it.colorSwatches) {
        const b = document.createElement('button');
        b.type = 'button';
        b.className = 'device-color-swatch' + (sw.active ? ' on' : '');
        b.style.background = `linear-gradient(135deg, ${sw.colors[0]} 50%, ${sw.colors[1]} 50%)`;
        b.title = sw.label;
        b.setAttribute('aria-label', sw.label);
        b.setAttribute('aria-pressed', String(!!sw.active));
        b.addEventListener('click', () => {
          for (const sib of row.querySelectorAll('.device-color-swatch')) {
            const on = sib === b;
            sib.classList.toggle('on', on);
            sib.setAttribute('aria-pressed', String(on));
          }
          sw.action?.();
        });
        row.append(b);
      }
      return row;
    }
    if (it.children) {
      const group = document.createElement('div');
      group.className = 'menu-sub';
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'menu-item menu-sub-toggle';
      btn.setAttribute('role', 'menuitem');
      btn.setAttribute('aria-haspopup', 'menu');
      btn.setAttribute('aria-expanded', 'false');
      const chk = document.createElement('span');
      chk.className = 'check';
      const txt = document.createElement('span');
      txt.className = 'txt';
      txt.textContent = it.label;
      const caret = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
      caret.setAttribute('class', 'menu-sub-caret');
      caret.setAttribute('viewBox', '0 0 24 24');
      caret.setAttribute('width', '16');
      caret.setAttribute('height', '16');
      caret.setAttribute('aria-hidden', 'true');
      caret.innerHTML = '<path d="M10 7l5 5-5 5z"/>';
      btn.append(chk, txt, caret);
      const body = document.createElement('div');
      body.className = 'menu menu-sub-body';
      body.classList.toggle('no-check', !it.children.some(ch => ch.checked));
      body.setAttribute('role', 'menu');
      body.setAttribute('aria-label', it.label);
      body.hidden = true;
      body.append(...it.children.map(ch => renderMenuEntry(ch)));
      let closeTimer = null;
      const setOpen = open => {
        clearTimeout(closeTimer);
        closeTimer = null;
        if (body.hidden === !open) return;
        body.hidden = !open;
        btn.setAttribute('aria-expanded', String(open));
        btn.classList.toggle('is-open', open);
        if (open) placeSubmenu(body, btn.getBoundingClientRect(), menu.getBoundingClientRect());
      };
      const focusFirst = () => body.querySelector('button:not(:disabled)')?.focus();
      group.addEventListener('pointerenter', () => setOpen(true));
      // The short delay lets the pointer cut across the row below on its way into the submenu.
      group.addEventListener('pointerleave', e => {
        clearTimeout(closeTimer);
        if (menu.contains(e.relatedTarget)) closeTimer = setTimeout(() => setOpen(false), 250);
      });
      btn.addEventListener('click', e => {
        setOpen(true);
        if (e.detail === 0) focusFirst(); // keyboard
      });
      group.addEventListener('keydown', e => {
        if (e.key === 'ArrowRight' && e.target === btn) { e.preventDefault(); setOpen(true); focusFirst(); }
        if (e.key === 'ArrowLeft' && body.contains(e.target)) { e.preventDefault(); setOpen(false); btn.focus(); }
      });
      group.append(btn, body);
      return group;
    }
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'menu-item' + (it.danger ? ' is-danger' : '');
    b.setAttribute('role', 'menuitem');
    b.disabled = !!it.disabled;
    const chk = document.createElement('span');
    chk.className = 'check';
    chk.textContent = it.checked ? '✓' : '';
    b.append(chk);
    if (it.icon) {
      const img = document.createElement('img');
      img.className = 'app-icon';
      img.src = it.icon;
      img.alt = '';
      b.append(img);
    }
    if (it.iconSvg) {
      const ic = document.createElement('span');
      ic.className = 'menu-svg';
      ic.innerHTML = it.iconSvg;
      b.append(ic);
    }
    const txt = document.createElement('span');
    txt.className = 'txt';
    if (it.quoted) {
      // Only the name gives way when it is long, so what the row does stays readable.
      const name = document.createElement('span');
      name.className = 'quoted-name';
      name.textContent = it.quoted;
      txt.classList.add('has-quoted');
      const [before, after] = it.label.split(NAME_HERE);
      txt.append(before, name, after);
    } else {
      txt.textContent = it.label;
    }
    b.append(txt);
    b.addEventListener('click', () => { closeMenu(); it.action?.(); });
    return b;
  };
  menu.replaceChildren(...items.map(it => renderMenuEntry(it)));
  menu.classList.toggle('compact', items.every(it => it.iconSvg));
  menu.classList.toggle('small', small);
  menu.classList.toggle('wide', wide);
  menu.dataset.anchor = anchor.id;
  menu.hidden = false;
  placeMenu(menu, anchor.getBoundingClientRect());
}

/** Keeps the menu inside the window: opens upward when there is more room above, scrolls when still too tall. */
function placeMenu(menu, r) {
  const MARGIN = 8;
  const GAP = 4;
  menu.style.maxHeight = '';
  menu.scrollTop = 0;
  const below = window.innerHeight - r.bottom - GAP - MARGIN;
  const above = r.top - GAP - MARGIN;
  const natural = menu.scrollHeight;
  const up = natural > below && above > below;
  const room = Math.max(up ? above : below, 0);
  menu.style.maxHeight = `${room}px`;
  const height = Math.min(natural, room);
  menu.style.top = `${up ? r.top - GAP - height : r.bottom + GAP}px`;
  const left = Math.min(r.left, window.innerWidth - menu.offsetWidth - MARGIN);
  menu.style.left = `${Math.max(left, MARGIN)}px`;
}

/** Puts a submenu to the right of its row. Short of room it narrows first, then overlaps the menu
    from below the row, so that the row stays under the pointer; it never flips to the left. */
function placeSubmenu(sub, row, parent) {
  const MARGIN = 8;
  const OVERLAP = 4;
  const PAD = 1 + parseFloat(getComputedStyle(sub).paddingTop); // border + padding, so the first item lines up with the row
  const MIN_WIDTH = 260;
  const right = parent.right - OVERLAP;
  const edge = window.innerWidth - MARGIN;
  sub.style.maxHeight = `${window.innerHeight - 2 * MARGIN}px`;
  sub.style.maxWidth = `${Math.min(320, Math.max(MIN_WIDTH, edge - right))}px`;
  const left = Math.min(right, edge - sub.offsetWidth);
  const top = left < right - 1 ? row.bottom : row.top - PAD;
  sub.style.left = `${Math.max(MARGIN, left)}px`;
  sub.style.top = `${Math.max(MARGIN, Math.min(top, window.innerHeight - MARGIN - sub.offsetHeight))}px`;
}

function closeMenu() {
  $('#menu').hidden = true;
}

let toastTimer = null;
/** The message is in the middle of the column with the device, which moves with the list and the window. */
function placeToast() {
  const t = $('#toast');
  if (t.hidden) return;
  const stage = $('.stage').getBoundingClientRect();
  t.style.setProperty('--toast-x', `${stage.left + stage.width / 2}px`);
  t.style.setProperty('--toast-room', `${stage.width - 24}px`);
}
new ResizeObserver(placeToast).observe($('.stage'));
// A window narrower than the page scrolls sideways.
addEventListener('scroll', placeToast, { passive: true });

/** `message` as for `askConfirm`. `done`: what was asked for went well. */
function toast(message, { done = false } = {}) {
  const t = $('#toast');
  // Without the name an Error made here puts before its text.
  if (typeof message === 'string') t.textContent = message.replace(/(^|。|\. )Error: /, '$1');
  else showButtonSentence(t, message);
  t.classList.toggle('is-done', done);
  t.hidden = false;
  placeToast();
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { t.hidden = true; }, 5000);
}

// ---------- rendering ----------

function iconForProfile(p) {
  if (!p) return null;
  if (p.id === 'common') return computerIcon(state.isMacos);
  const appName = p.app || p.name;
  return state.appIcons.get(appName) ?? null;
}

async function ensureProfileIcons() {
  let changed = false;
  for (const p of profiles()) {
    if (p.id === 'common') continue;
    const appName = p.app || p.name;
    if (!appName || state.appIcons.has(appName)) continue;
    state.appIcons.set(appName, null);
    try {
      const icon = await backend.appIcon?.(appName);
      if (icon) {
        state.appIcons.set(appName, icon);
        changed = true;
      }
    } catch {
      /* ignore icon lookup error */
    }
  }
  if (changed) updateProfileButton();
}

function updateProfileButton() {
  const curProf = profile();
  if (!curProf) return;
  $('#profile-name').textContent = profileLabel(curProf);
  const iconEl = $('#profile-icon');
  if (!iconEl) return;
  const icon = iconForProfile(curProf);
  if (icon) {
    iconEl.src = icon;
    iconEl.hidden = false;
  } else {
    iconEl.removeAttribute('src');
    iconEl.hidden = true;
  }
}

let iconImagesLoading = false;
let iconImagesPending = false;
async function ensureIconImages() {
  if (!state.config) return;
  if (iconImagesLoading) {
    iconImagesPending = true;
    return;
  }
  const missing = new Set();
  for (const p of profiles()) {
    for (const b of Object.values(p.bindings ?? {})) {
      if (b.iconImage && !state.iconImages.has(b.iconImage)) missing.add(b.iconImage);
      if (b.longIconImage && !state.iconImages.has(b.longIconImage)) missing.add(b.longIconImage);
    }
  }
  if (missing.size === 0) return;
  iconImagesLoading = true;
  try {
    const ids = [...missing];
    const loaded = (await backend.getIconImages?.(ids)) ?? {};
    let changed = false;
    for (const id of ids) {
      const url = loaded[id] ?? null;
      state.iconImages.set(id, url);
      if (url) changed = true;
    }
    if (changed) {
      renderStage();
      renderList();
      renderInspectorWhenIdle();
      const pModal = $('#print-modal');
      if (pModal && !pModal.hidden) renderPrintModal();
    }
  } catch (e) {
    console.warn('getIconImages failed:', e);
  } finally {
    iconImagesLoading = false;
    if (iconImagesPending) {
      iconImagesPending = false;
      ensureIconImages();
    }
  }
}

function refresh({ preserveComposingInspector = false, keepTyped = true } = {}) {
  const prevShownId = state.shownId;
  if (!profiles().some(p => p.id === state.profile)) {
    state.profile = 'common';
  }
  if (state.config) prefs.set('profile', state.profile);
  updateProfileButton();
  ensureProfileIcons();
  ensureIconImages();
  state.index = buildIndex(instances(), state.layouts);
  state.connected = connectedInstances(instances(), state.layouts, state.ports);
  if (!state.everConnected && everConnected(instances(), state.connected, prefs.get('everConnected', false) === true)) {
    state.everConnected = true;
    prefs.set('everConnected', true);
  }
  const current = shown();
  if (!(state.userPicked && current)) {
    const next = pickDefaultInstance(instances(), state.connected);
    if (next?.id !== state.shownId) state.selectedControl = null;
    state.shownId = next?.id ?? null;
  }
  const shownLayout = state.layouts[shown()?.layout];
  if (!shownLayout?.controls.some(c => c.id === state.selectedControl && (c.id !== MASTER || lcd.master))) {
    state.selectedControl = pickDefaultControl(shownLayout)?.id ?? null;
  }
  if (state.userPicked && state.shownId) prefs.set('device', state.shownId);
  renderTabs();
  renderStage();
  renderList();
  if (preserveComposingInspector && prevShownId === state.shownId) renderInspectorWhenIdle();
  else renderInspector({ keepTyped });
  renderBanner();
  firstDevice?.update();
}

let openDeviceMenuFor = null;

function renderTabs() {
  $('#device-tabs').replaceChildren(...instances().map(inst => {
    const on = state.connected.has(inst.id);
    const active = inst.id === state.shownId;
    const wrap = document.createElement('div');
    wrap.className = 'seg-tab ' + (on ? 'on' : 'off') + (active ? ' active' : '');

    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'seg-main';
    b.setAttribute('aria-pressed', String(active));
    b.title = on ? tr('接続中') : tr('未接続');
    b.innerHTML = '<span class="dot"></span><span class="label"></span>';
    b.querySelector('.label').textContent = inst.name;
    b.addEventListener('click', () => {
      stopRecording();
      state.shownId = inst.id;
      state.userPicked = true;
      state.selectedControl = null;
      refresh();
    });

    const more = document.createElement('button');
    more.type = 'button';
    more.id = `device-more-${inst.id}`;
    more.className = 'seg-more';
    more.setAttribute('aria-haspopup', 'menu');
    more.setAttribute('aria-label', tr`${inst.name}のメニュー`);
    more.title = tr`${inst.name}の名前変更・削除`;
    more.innerHTML = '<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><circle cx="6" cy="12" r="1.7"/><circle cx="12" cy="12" r="1.7"/><circle cx="18" cy="12" r="1.7"/></svg>';
    more.addEventListener('click', e => {
      e.stopPropagation();
      openDeviceMenuFor?.(more, inst);
    });

    wrap.append(b, more);
    return wrap;
  }));
}

/** Makes the titles below each knob part of it for the mouse: clicking them selects the knob. */
function addKnobTitleAreas(svg, layout) {
  for (const c of layout.controls) {
    if (c.kind !== 'knob' || (c.inactive && !(c.id === MASTER && lcd.master))) continue;
    const area = document.createElementNS('http://www.w3.org/2000/svg', 'rect');
    const attrs = { class: 'knob-titles', x: c.x - 46, y: c.y + c.r, width: 92, height: 36 };
    for (const [name, value] of Object.entries(attrs)) area.setAttribute(name, value);
    svg.querySelector(`[data-control="${CSS.escape(c.id)}"]`)?.prepend(area);
  }
}

/** The switch above the board belongs to the device shown there. Set once the pictures are supported. */
let renderFloatSwitch = () => {};

/** The screen of the FM-1: whether its window is offered, what it shows now (a data URL), whether only the strip above is used, whether it is set to off, whether its window is open, and whether its upper and lower strip are in use. */
const lcd = { shown: false, picture: null, blank: false, open: false, off: false, master: false, strips: [true, false] };
// For looking at it in a browser: ?master, ?master=off with the screen turned off by it, or ?master=both or lower for the strips in use
if (!tauri && new URLSearchParams(location.search).has('master')) {
  const how = new URLSearchParams(location.search).get('master'), off = how === 'off';
  Object.assign(lcd, { shown: true, master: true, off, strips: [how !== 'lower', how === 'both' || how === 'lower'] });
  if (off) state.masterTurn = 0; // where it turns the screen off
}
/** The firmware of the connected FM-1: what there is to tell, and which of it was closed since the app opened. */
const firmware = { kind: null, name: null, closed: null };
// For looking at it in a browser: ?firmware=old
if (!tauri) Object.assign(firmware, { kind: new URLSearchParams(location.search).get('firmware'), name: 'demo' });
const shownFirmwareNotice = () => firmwareNotice({ ...firmware, layoutId: shown()?.layout, skipped: prefs.get('firmwareSkipped', null) });
/** Three tiles, and a place for one more. */
const LCD_ICON = 'M4 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM15 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM4 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1zM17.5 14v7M14 17.5h7';

/** The screen of the device opens the window that sets what it shows. It is drawn larger than it is, to be read. */
function addLcdButton(svg, layout) {
  const place = layout.shapes.find(s => s.style === 'dashed');
  if (!place || !lcd.shown) return;
  const ns = 'http://www.w3.org/2000/svg';
  const make = (name, attrs) => {
    const node = document.createElementNS(ns, name);
    for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, v);
    return node;
  };
  const rim = SCREEN_RIM, size = place.w - rim, x = place.x + rim / 2, y = place.y + rim / 2;
  const box = { x, y, width: size, height: size };
  const name = make('text', { class: 'name', x: x + size / 2, y: y - rim - 5.5, 'text-anchor': 'middle' });
  // Beside kanji a small gap is enough. Latin letters follow the names of the knobs: capitals, one weight.
  const settings = make('tspan', lang === 'ja' ? { class: 'lcd-name-ja', dx: 1.5 } : { dx: 4 });
  settings.textContent = tr('設定').toUpperCase();
  name.append('DISPLAY', settings);
  const g = make('g', { class: lcd.open ? 'lcd-button selected' : 'lcd-button', role: 'button', tabindex: '0', 'aria-label': tr('ディスプレイ設定') });
  g.append(make('rect', { class: 'lcd-hit', x: x - rim, y: y - rim, width: size + 2 * rim, height: size + 2 * rim, rx: place.r + rim / 2 }), make('rect', { ...box, fill: '#000' }));
  const { picture } = lcd;
  if (picture) g.append(make('image', { ...box, href: picture }));
  if (lcd.blank) {
    const width = 44;
    const icon = make('svg', { class: 'lcd-icon', x: x + (size - width) / 2, y: y + (size - width) / 2, width, height: width, viewBox: '0 0 24 24' });
    icon.append(make('path', { d: LCD_ICON }));
    g.append(icon);
  }
  if (lcd.off) {
    const off = make('text', { class: 'lcd-off', x: x + size / 2, y: y + size / 2, 'text-anchor': 'middle', 'dominant-baseline': 'central' });
    off.textContent = 'OFF';
    g.append(off);
  }
  g.append(make('rect', { class: 'lcd-ring', x: x - rim - 3, y: y - rim - 3, width: size + 2 * rim + 6, height: size + 2 * rim + 6, rx: place.r + rim / 2 + 3 }));
  const open = () => tauri?.core.invoke('open_lcd').catch(e => toast(String(e)));
  g.addEventListener('click', open);
  g.addEventListener('keydown', e => {
    if (e.key !== 'Enter' && e.key !== ' ') return;
    e.preventDefault();
    open();
  });
  g.append(name);
  svg.append(g);
}

/** The two lines under the MASTER knob; null while it sets nothing or cannot be used. */
const masterLines = config => (lcd.master ? masterSets(config?.masterSwitch) : null);

async function setupLcd() {
  let latest = 0;
  async function read() {
    const request = ++latest;
    const [picture, blank, shown, notice, master, isOff, strips] = await tauri.core.invoke('lcd_board');
    if (latest !== request) return;
    const visibilityChanged = lcd.shown !== shown || lcd.master !== master, masterChanged = lcd.master !== master;
    const layout = !lcd.picture || lcd.blank !== blank || lcd.off !== isOff;
    const others = String(lcd.strips) !== String(strips);
    Object.assign(lcd, { shown, picture, blank, master, off: isOff, strips });
    if (masterChanged) redrawFloat();
    const [kind, name] = notice ?? [null, null];
    if (firmware.kind !== kind || firmware.name !== name) {
      Object.assign(firmware, { kind, name });
      renderBanner();
    }
    if (visibilityChanged) refresh({ preserveComposingInspector: true });
    else if (layout) renderStage();
    else if (picture) document.querySelector('.lcd-button image')?.setAttribute('href', picture);
    if (others && !visibilityChanged && state.selectedControl === MASTER) renderInspector();
  }
  const update = () => read().catch(e => log(tr`ディスプレイを表示できませんでした: ${e}`, 'error'));
  await tauri.event.listen('lcd-status', update);
  await tauri.event.listen('lcd-picture', update);
  await read();
}

function renderStage() {
  const inst = shown();
  renderFloatSwitch();
  const board = $('#board');
  board.replaceChildren();
  const swapBtn = $('#swap-mode-btn');
  if (swapBtn) {
    swapBtn.hidden = !inst;
    swapBtn.setAttribute('aria-checked', String(state.swapMode));
  }
  board.classList.toggle('swap-mode', state.swapMode);
  const relearning = instances().find(i => i.id === state.relearn);
  if (state.learning || relearning) {
    renderLearningBoard(board, state.layouts[state.learning ?? relearning.layout]);
    return;
  }
  if (!inst) return;
  const layout = state.layouts[inst.layout];
  const on = state.connected.has(inst.id) || !state.everConnected;
  $('#offline').hidden = on;
  board.classList.toggle('disconnected', !on);
  const deviceTheme = resolveDeviceTheme(layout.id, inst.color);
  const svg = renderLayout(layout, key => displayText(`${ownerOf(inst)}/${key}`), {
    deviceTheme,
    largeIcons: true,
    largeText: true,
    highlightSurface: deviceTheme
      ? { tap: deviceTheme.key, long: deviceTheme.key, knob: deviceTheme.body }
      : undefined,
    knob: lcd.master ? { turn: state.masterTurn, sets: masterLines(state.config) } : null,
  });
  addKnobTitleAreas(svg, layout);
  addLcdButton(svg, layout);
  // Crop to the body and pin it to the top so every device starts at the same height on the stage.
  const bodyRect = layout.shapes.find(s => s.type === 'rect' && s.style === 'body');
  if (bodyRect) {
    svg.setAttribute('viewBox', `${bodyRect.x} ${bodyRect.y} ${bodyRect.w} ${bodyRect.h + (deviceTheme?.bodyDepth ?? 0)}`);
    svg.setAttribute('preserveAspectRatio', 'xMidYMin meet');
  }
  svg.addEventListener('pointerover', e => {
    const g = e.target.closest('.control');
    if (!g || g.matches('.inactive') || (state.swapMode && isMaster(g))) return;
    svg.querySelector(`[data-ring-for="${CSS.escape(g.dataset.control)}"]`)?.classList.add('hover');
  });
  svg.addEventListener('pointerout', e => {
    const g = e.target.closest('.control');
    if (!g) return;
    if (e.relatedTarget && g.contains(e.relatedTarget)) return;
    svg.querySelector(`[data-ring-for="${CSS.escape(g.dataset.control)}"]`)?.classList.remove('hover');
  });
  svg.addEventListener('click', e => {
    if (state.swapMode) return; // setupSwapDrag tells a click from a drag
    const g = e.target.closest('.control');
    if (g && !g.matches('.inactive')) selectControl(g.dataset.control);
  });
  svg.addEventListener('contextmenu', e => {
    const g = e.target.closest('.control');
    if (!g || g.matches('.inactive') || isMaster(g)) return;
    e.preventDefault();
    const ctrl = layout.controls.find(c => c.id === g.dataset.control);
    if (ctrl) openControlContextMenu(e.clientX, e.clientY, inst, ctrl);
  });
  if (state.swapMode) {
    setupSwapDrag(svg, inst, layout);
  }
  board.append(svg);
  markSelected();
}

/** While registering a unit: the model's figure with the control to press (Pad 1) blinking. */
function renderLearningBoard(board, layout) {
  $('#offline').hidden = true;
  board.classList.remove('disconnected');
  const svg = renderLayout(layout, () => '', {
    deviceTheme: resolveDeviceTheme(layout.id, null),
  });
  const note = firstNote(layout);
  const target = layout.controls.find(c => !c.inactive && c.kind !== 'knob' && c.note === note);
  if (target) {
    svg.querySelector(`[data-control="${CSS.escape(target.id)}"]`)?.classList.add('learn-target');
    svg.querySelector(`[data-ring-for="${CSS.escape(target.id)}"]`)?.classList.add('learn-target');
  }
  board.append(svg);
}

/** A button in a sentence: its name, or what it types, after the icon that was chosen for it. */
const sentenceButton = b => ({ name: b.label || actionText(b.press), icon: b.icon, iconImage: b.iconImage });

/** That in a frame. */
function buttonNameEl({ name, icon, iconImage }) {
  const node = document.createElement('span');
  node.className = 'button-name';
  const image = resolveIconImage(iconImage);
  if (image) {
    const img = document.createElement('img');
    img.src = image;
    img.alt = '';
    node.append(img);
  } else if (icon && Object.hasOwn(ICONS, icon)) {
    node.append(iconSvg(icon, 14));
  }
  node.append(name);
  return node;
}

/** Fills `node` with a sentence that starts with a button. Lines break between clauses, so that no line is left with the last character or two. */
function showButtonSentence(node, { button, text }) {
  const [first, ...rest] = text.split(/(?<=[。、])/);
  node.replaceChildren(buttonNameEl(button), ` ${first}`, ...rest.map(clause => {
    const part = document.createElement('span');
    part.className = 'clause';
    part.textContent = clause;
    return part;
  }));
}

const SIDE_NAMES = { tap: tr('短押し'), long: tr('長押し') };

/** The two sides of the button `control`, drawn over it: the tap above, the long press below. `usable`: those that can be marked; the others are empty or, on the button it is dragged to, cannot take it. `ring`: of the button, whose line goes around the side that is marked. `taken`: it is the button that is dragged. */
function buttonHalves(control, { usable, ring, taken = false }) {
  const make = (tag, attrs) => {
    const node = document.createElementNS('http://www.w3.org/2000/svg', tag);
    for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, v);
    return node;
  };
  // As it is drawn: a theme can place and size a button other than the layout does.
  const [x, y, w, h, radius] = ['x', 'y', 'width', 'height', 'rx'].map(name => Number(control.querySelector('.face').getAttribute(name)));
  const r = Math.min(radius, h / 2);
  const mid = y + h / 2;
  const banSign = (cy, size) => {
    const [cx, br] = [x + w / 2, size / 2], d = br * Math.SQRT1_2;
    const g = make('g', { class: 'drop-ban' });
    g.append(make('circle', { cx, cy, r: br, 'stroke-width': size / 7 }), make('path', { d: `M${cx - d} ${cy - d}L${cx + d} ${cy + d}`, 'stroke-width': size / 7 }));
    return g;
  };
  const half = (side, edge, turn) => {
    const g = make('g', { class: `drop-half${usable.includes(side) ? '' : ' is-unusable'}` });
    const inward = edge < mid ? r : -r;
    g.append(make('path', { d: `M${x} ${mid}V${edge + inward}a${r} ${r} 0 0 ${turn} ${r} ${-inward}H${x + w - r}a${r} ${r} 0 0 ${turn} ${r} ${inward}V${mid}Z` }));
    if (!taken && !usable.includes(side)) {
      if (usable.length) g.append(banSign((edge + mid) / 2, Math.min(18, h / 3)));
      return g;
    }
    const text = make('text', { x: x + w / 2, y: (edge + mid) / 2, 'text-anchor': 'middle', 'dominant-baseline': 'central', 'font-size': Math.min(16, w / 5, h / 3) });
    text.textContent = usable.includes(side) ? SIDE_NAMES[side] : tr('空');
    g.append(text);
    return g;
  };
  const halves = { tap: half('tap', y, 1), long: half('long', y + h, 0) };
  const node = make('g', { class: `drop-halves ${taken ? 'is-source' : 'is-target'}` });
  // Behind both, or what is written on the button shows through the line where they meet.
  node.append(make('rect', { x, y, width: w, height: h, rx: r }), halves.tap, halves.long);
  if (!taken && !usable.length) node.append(banSign(mid, Math.min(w, h) * .5));
  return {
    node,
    /** The side at that height, usable or not. The node has to be in the drawing. */
    sideAt: clientY => (clientY > halves.long.querySelector('path').getBoundingClientRect().top ? 'long' : 'tap'),
    mark(side) {
      for (const [name, g] of Object.entries(halves)) {
        const on = name === side && usable.includes(name);
        g.classList.toggle('on', on);
        const line = getComputedStyle(ring);
        const path = g.querySelector('path');
        path.setAttribute('style', on ? `stroke: ${line.stroke}; stroke-width: ${line.strokeWidth}` : '');
        // Not across the middle while the button is as it was: its name is there.
        path.setAttribute('d', path.getAttribute('d').replace(/Z?$/, node.classList.contains('is-hint') ? '' : 'Z'));
        if (on) node.append(g); // its line goes over the other side
      }
    },
  };
}

/**
 * Drag-and-drop on the SVG board while swapMode is active.
 *
 * the button taken              | what moves     | dropped on another button
 * dragged off at once           | all of it      | the two change places
 * held for SIDE_HOLD_MS first   | one side of it | that side and one of the other button change places
 *
 * Let go in the button before either, it was a click: that selects it, as it does outside this mode.
 *
 * Held, it splits in two: the side under the pointer is the one that is taken, and moving up and down in the
 * button picks the other. The button it is dragged to takes it on the same side, and when it is kept over that
 * one for SIDE_HOLD_MS as well, that splits too and takes it on the side under the pointer.
 *
 * Dropped anywhere else, or on a side that cannot take it, nothing changes. Kept over such a side for
 * REFUSAL_HOLD_MS, the drag ends there and a dialog says why.
 */
function setupSwapDrag(svg, inst, layout) {
  let dragFrom = null;
  let dragFromEl = null;
  let dragPointer = null;
  let dragProfile = null;
  let hasLeft = false; // the button that was taken: it is no click any more, also when it is brought back
  let dragSide = null; // the side that is taken, or null for the whole button
  let dragHalves = null;
  let grabTimer = null;
  let settleTimer = null;
  let settlingOn = null; // the other side, while it is not certain that the pointer stays there
  let hoverTarget = null;
  let hoverTargetEl = null;
  let halves = null; // of the button it is over, while one side is dragged
  let usable = []; // the sides of that button which can take it
  let isSplit = false;
  let splitTimer = null;
  let refusalTimer = null; // runs while it is over a side that cannot take it
  let pointerY = 0;

  const ringOf = c => svg.querySelector(`[data-ring-for="${CSS.escape(c.id)}"]`);
  const bindingAt = c => bindingOf(`${ownerOf(inst)}/${c.id}`);

  const stopRefusing = () => {
    clearTimeout(refusalTimer);
    refusalTimer = null;
  };

  const leaveTarget = () => {
    clearTimeout(splitTimer);
    isSplit = false;
    stopRefusing();
    halves?.node.remove();
    halves = null;
    usable = [];
    if (hoverTarget) ringOf(hoverTarget)?.classList.remove('drag-target');
    hoverTargetEl?.classList.remove('drag-target');
    hoverTarget = null;
    hoverTargetEl = null;
  };

  const pointedSide = () => (isSplit ? halves.sideAt(pointerY) : dragSide);

  /** Why it cannot go where it is now, or null. */
  const refusalHere = () => {
    const why = sideRefusal(bindingAt(dragFrom), dragSide, bindingAt(hoverTarget), pointedSide());
    return why && { button: sentenceButton(why.button), text: why.text };
  };

  /** Ends the drag, with everything where it was, and says why. */
  const refuse = () => {
    const why = svg.isConnected && hoverTarget && halves ? refusalHere() : null;
    const pointer = dragPointer;
    clearDrag();
    try { svg.releasePointerCapture(pointer); } catch { /* ignore */ }
    if (why) askConfirm(tr('ここには設定できません'), why, tr('閉じる'), { okOnly: true, unprompted: true });
  };

  /** Marks the side it would go into. */
  const showTarget = () => {
    if (!halves) return;
    halves.mark(pointedSide());
    if (!refusalHere()) stopRefusing();
    else refusalTimer ??= setTimeout(refuse, REFUSAL_HOLD_MS);
  };

  const enterTarget = (c, el) => {
    hoverTarget = c;
    hoverTargetEl = el;
    el.classList.add('drag-target');
    if (!dragSide) {
      ringOf(c)?.classList.add('drag-target');
      return;
    }
    usable = ['tap', 'long'].filter(side => swapSides(bindingAt(dragFrom), dragSide, bindingAt(c), side));
    halves = buttonHalves(el, { usable, ring: ringOf(c) });
    halves.node.classList.add('is-hint'); // only the line, over what is written on the button
    svg.append(halves.node);
    showTarget();
    if (!usable.length) return;
    splitTimer = setTimeout(() => {
      isSplit = true;
      halves.node.classList.remove('is-hint');
      showTarget();
    }, SIDE_HOLD_MS);
  };

  /** The dashed line around the side that is taken, while the other can still be picked: once it left the button, only where it goes has one. */
  const showChoosing = on => {
    dragHalves.node.classList.toggle('is-choosing', on);
    // The line of a selected button would fill the gaps of the dashes.
    ringOf(dragFrom).style.display = on ? 'none' : '';
  };

  const takeSide = side => {
    dragSide = side;
    dragHalves.mark(side);
  };

  const splitTaken = () => {
    const b = bindingAt(dragFrom);
    const there = ['tap', 'long'].filter(side => hasSide(b, side));
    if (!there.length) return;
    dragHalves = buttonHalves(dragFromEl, { usable: there, ring: ringOf(dragFrom), taken: true });
    svg.append(dragHalves.node);
    showChoosing(true);
    takeSide(sideToTake(b, dragHalves.sideAt(pointerY)));
  };

  const stopSettling = () => {
    clearTimeout(settleTimer);
    settlingOn = null;
  };

  /** Moving in the button that was split picks a side. Not at once: the way out of the button can lead across the other one. */
  const pickSide = () => {
    const side = dragHalves.sideAt(pointerY);
    if (side === dragSide || !hasSide(bindingAt(dragFrom), side)) { stopSettling(); return; }
    if (settlingOn === side) return;
    settlingOn = side;
    settleTimer = setTimeout(() => {
      stopSettling();
      takeSide(side);
    }, SIDE_SETTLE_MS);
  };

  const clearDrag = () => {
    leaveTarget();
    clearTimeout(grabTimer);
    stopSettling();
    if (dragHalves) showChoosing(false);
    dragHalves?.node.remove();
    dragHalves = null;
    dragSide = null;
    dragFromEl?.classList.remove('drag-source');
    dragFrom = null;
    dragFromEl = null;
    dragPointer = null;
  };

  svg.addEventListener('pointerdown', e => {
    if (e.button !== 0 || dragFrom || undoRunning) return;
    const g = e.target.closest('.control');
    if (!g || g.matches('.inactive') || isMaster(g)) return;
    const c = layout.controls.find(x => x.id === g.dataset.control);
    if (!c) return;
    e.preventDefault();
    closeMenu(); // or Escape would close that and leave the drag
    leaveTypedField(); // the press takes the focus from nothing
    dragFrom = c;
    dragProfile = state.profile;
    dragFromEl = g;
    dragPointer = e.pointerId;
    pointerY = e.clientY;
    hasLeft = false;
    g.classList.add('drag-source');
    if (c.kind !== 'knob') grabTimer = setTimeout(splitTaken, SIDE_HOLD_MS);
    try { svg.setPointerCapture(e.pointerId); } catch { /* ignore */ }
  });

  const follow = e => {
    pointerY = e.clientY;
    const hitEl = document.elementFromPoint(e.clientX, e.clientY)?.closest('.control');
    if (dragHalves) showChoosing(hitEl === dragFromEl);
    if (hitEl !== dragFromEl) {
      hasLeft = true;
      clearTimeout(grabTimer); // it left with the whole button
      stopSettling();
    } else if (dragSide) {
      pickSide();
    }
    const hitCtrl = hitEl && !hitEl.matches('.inactive') && !isMaster(hitEl)
      ? layout.controls.find(x => x.id === hitEl.dataset.control)
      : null;
    const compatible = hitCtrl && hitCtrl.id !== dragFrom.id && (hitCtrl.kind === 'knob') === (dragFrom.kind === 'knob');
    if (hoverTarget && hoverTarget.id !== hitCtrl?.id) leaveTarget();
    if (compatible && !hoverTarget) enterTarget(hitCtrl, hitEl);
    showTarget();
  };
  svg.addEventListener('pointermove', e => { if (dragFrom && e.pointerId === dragPointer) follow(e); });

  const finish = async e => {
    if (!dragFrom || e.pointerId !== dragPointer) return;
    follow(e); // it can be let go elsewhere than it was last seen
    const from = dragFrom;
    const to = hoverTarget;
    const fromSide = dragSide;
    const toSide = halves && pointedSide();
    const refused = halves && refusalHere();
    clearDrag();
    if (!hasLeft && !fromSide) { selectControl(from.id); return; }
    if (!to || refused || state.profile !== dragProfile) return;
    if (!fromSide) await swapControls(inst, from, to);
    else await swapControlSides(inst, from, fromSide, to, toSide);
  };

  svg.addEventListener('pointerup', finish);
  for (const type of ['pointercancel', 'lostpointercapture']) svg.addEventListener(type, e => { if (e.pointerId === dragPointer) clearDrag(); });
  svg.addEventListener('contextmenu', clearDrag);

  // A finger or a pen that was held still asks for the menu as well, though here it was held to take a side.
  // The right button, of a mouse or of a pen, still opens it.
  let wasHeld = false;
  svg.addEventListener('pointerdown', e => { wasHeld = e.pointerType !== 'mouse' && e.button === 0; }, { capture: true });
  svg.addEventListener('contextmenu', e => {
    if (!wasHeld) return;
    e.preventDefault();
    e.stopPropagation();
  }, { capture: true });
}

/** `write` sends whole lists, so make them inside it: the bindings being saved are waited for first, and those that come later wait for it. */
async function commitConfig(write) {
  try {
    return await enqueueBindingSave.alone(async () => {
      const next = await write(backend);
      undo.clear();
      state.config = next;
      return true;
    });
  } catch (e) {
    failedCommits += 1;
    throw e;
  }
}
/** How many of these failed, for an update that is waiting for them. */
let failedCommits = 0;

let runningMutations = 0;
/** Blocks stale saves of `queueKeys`, and the whole panel until the returned function is called, so nothing typed meanwhile is lost. */
function beginBindingMutation(queueKeys) {
  const end = bindingMutationGuard.beginMutation(queueKeys);
  let ended = false;
  runningMutations += 1;
  $('#inspector').inert = true;
  return () => {
    if (ended) return;
    ended = true;
    end();
    runningMutations -= 1;
    if (runningMutations === 0) $('#inspector').inert = false;
  };
}

/** What an edit can change (`part` of `save`) in each side of a button. */
const PARTS_OF = { press: ['title', 'icon', 'press'], longPress: ['long'] };

/** `slotsOf`: the sides whose drafts go; `replaced`: the sides that are new, so what could not be written there is not tried again. */
async function saveBindingBatch(profileId, updates, slotsOf = () => ['press', 'longPress'], replaced = slotsOf) {
  const next = await backend.setBindings(updates, profileId);
  state.config = next;
  for (const key of Object.keys(updates)) {
    const part = replaced(key).flatMap(slot => PARTS_OF[slot]);
    if (part.length) unsavedEdits.saved(`${profileId}\0${key}`, unsavedEdits.mark(), { part, whole: true });
  }
  for (const key of Object.keys(updates)) {
    for (const slot of slotsOf(key)) state.drafts.delete(`${key}|${slot}`);
  }
}

// ---------- undo (⌘Z / Ctrl+Z): the last removal, paste or swap, once ----------
// An import is not one of them: it replaces everything, and the dated backup is the way back.

const undo = createUndo();

/** The profile's own bindings at `keys`, as `set_bindings` takes them (null: none). */
function ownBindingsAt(profileId, keys) {
  const own = profiles().find(p => p.id === profileId)?.bindings ?? {};
  return Object.fromEntries(keys.map(k => [k, own[k] ? structuredClone(own[k]) : null]));
}

/**
 * Call inside the save queue, right before and after the write, so `before` is what was really there.
 * `draftPairs`: of a swap, what `swapDrafts` was given. Taking it back is the same swap again.
 */
function recordBindingUndo(profileId, before, after, draftPairs = null) {
  undo.record({ profileId, before, after: structuredClone(after), draftPairs });
}

async function putBindingsBack(entry, values) {
  const keys = Object.keys(values);
  const devices = new Set(instances().map(i => i.id));
  if (!profiles().some(p => p.id === entry.profileId)) return false;
  if (!keys.every(k => devices.has(ownerOfKey(k)[0]))) return false;
  stopRecording();
  flushAllTitleFields();
  disposeTitleFields(keys);
  const queueKeys = keys.map(k => `${entry.profileId}\0${k}`);
  const endMutation = beginBindingMutation(queueKeys);
  try {
    // What was left unfinished would hide what is back, but only on the side that comes back. A swap takes it along.
    const changed = k => changedSlots(entry.before[k], entry.after[k]);
    await enqueueBindingSave(queueKeys, () => saveBindingBatch(entry.profileId, structuredClone(values), entry.draftPairs ? () => [] : changed, changed));
    if (entry.draftPairs && state.profile === entry.profileId) swapDrafts(entry.draftPairs);
    // Shown where it happened, or the toast would speak of something that cannot be seen.
    if (state.profile !== entry.profileId) {
      state.profile = entry.profileId;
      state.drafts.clear();
      state.selectedControl = null;
    }
  } finally {
    endMutation();
    refresh();
  }
  return true;
}

let undoRunning = false;
/** `way`: 'undo' or 'redo'. Nothing happens when there is nothing to take back. */
async function runUndo(way) {
  if (undoRunning) return;
  undoRunning = true;
  closeMenu(); // what it would do is for the profile shown now
  try {
    // An edit still on its way to the file counts as made: it goes first, and empties this if it is one that does.
    stopRecording();
    flushAllTitleFields();
    await enqueueBindingSave.flushAll();
    const entry = way === 'undo' ? undo.takeUndo() : undo.takeRedo();
    if (!entry) return;
    const values = way === 'undo' ? entry.before : entry.after;
    const done = await putBindingsBack(entry, values);
    // Nowhere to put it back: it is dropped without a word.
    if (!done) { undo.clear(); return; }
    toast(way === 'undo' ? tr('元に戻しました') : tr('やり直しました'), { done: true });
  } catch (e) {
    undo.clear();
    toast(`${way === 'undo' ? tr('元に戻せませんでした') : tr('やり直せませんでした')}: ${e}`);
  } finally {
    undoRunning = false;
  }
}

/** What is still being filled in goes with the button, or the side of it, that it is for. `pairs`: of `bindingKey|slot`. */
function swapDrafts(pairs) {
  for (const [a, b] of pairs) {
    const [atA, atB] = [state.drafts.get(a), state.drafts.get(b)];
    for (const [k, draft] of [[a, atB], [b, atA]]) {
      if (draft) state.drafts.set(k, draft);
      else state.drafts.delete(k);
    }
  }
}

/** Swaps all bindings (tap + long press, or cw + ccw for knobs) between two compatible controls. */
async function swapControls(inst, a, b) {
  stopRecording();
  leaveTypedField();
  flushAllTitleFields();
  const profileId = state.profile, owner = ownerOf(inst);
  const isKnob = a.kind === 'knob';
  const suffixes = isKnob ? [':cw', ':ccw'] : [''];
  disposeTitleFields(suffixes.flatMap(s => [`${owner}/${a.id}${s}`, `${owner}/${b.id}${s}`]));
  const queueKeys = suffixes.flatMap(s => [`${profileId}\0${owner}/${a.id}${s}`, `${profileId}\0${owner}/${b.id}${s}`]);
  let swapped = false;
  const endMutation = beginBindingMutation(queueKeys);
  try {
    await enqueueBindingSave(queueKeys, async () => {
      const prof = profiles().find(p => p.id === profileId);
      const updates = {};
      for (const s of suffixes) {
        const kA = `${owner}/${a.id}${s}`;
        const kB = `${owner}/${b.id}${s}`;
        const valA = prof?.bindings[kA] ?? null;
        const valB = prof?.bindings[kB] ?? null;
        if (!valA && !valB) continue;
        updates[kA] = valB;
        updates[kB] = valA;
      }
      const pairs = suffixes.flatMap(s => ['press', 'longPress'].map(slot => [`${owner}/${a.id}${s}|${slot}`, `${owner}/${b.id}${s}|${slot}`]));
      // Something unfinished alone changes places as well, and is taken back the same way.
      if (pairs.flat().some(k => state.drafts.has(k))) {
        for (const s of suffixes) for (const c of [a, b]) updates[`${owner}/${c.id}${s}`] ??= null;
      }
      if (Object.keys(updates).length) {
        const before = ownBindingsAt(profileId, Object.keys(updates));
        await saveBindingBatch(profileId, updates, () => [], () => ['press', 'longPress']);
        if (state.profile === profileId) swapDrafts(pairs);
        recordBindingUndo(profileId, before, updates, pairs);
        swapped = true;
      }
    });
    if (swapped) {
      log(tr`${a.label}と${b.label}を入れ替えました`, 'info');
    }
  } catch (e) {
    toast(tr`入れ替えられませんでした: ${e}`);
  } finally {
    endMutation();
    refresh();
  }
}

const NO_LONGER_FITS = tr('ボタンの内容が変わりました。もう一度お試しください');

/** Swaps one side ('tap' or 'long') of button `a` with one of `b`. */
async function swapControlSides(inst, a, sideA, b, sideB) {
  stopRecording();
  leaveTypedField();
  flushAllTitleFields();
  const profileId = state.profile, owner = ownerOf(inst);
  const kA = `${owner}/${a.id}`, kB = `${owner}/${b.id}`;
  disposeTitleFields([kA, kB]);
  const queueKeys = [kA, kB].map(k => `${profileId}\0${k}`);
  const endMutation = beginBindingMutation(queueKeys);
  try {
    await enqueueBindingSave(queueKeys, async () => {
      const before = ownBindingsAt(profileId, [kA, kB]);
      // An edit still being saved when it was dropped can have changed what fits.
      const moved = hasSide(before[kA], sideA) && swapSides(before[kA], sideA, before[kB], sideB);
      if (!moved) throw new Error(NO_LONGER_FITS);
      const updates = { [kA]: moved.from, [kB]: moved.to };
      const slot = side => (side === 'long' ? 'longPress' : 'press');
      await saveBindingBatch(profileId, updates, () => [], k => [slot(k === kA ? sideA : sideB)]);
      const pairs = [[`${kA}|${slot(sideA)}`, `${kB}|${slot(sideB)}`]];
      if (state.profile === profileId) swapDrafts(pairs);
      recordBindingUndo(profileId, before, updates, pairs);
    });
    log(tr`${a.label}の${SIDE_NAMES[sideA]}と${b.label}の${SIDE_NAMES[sideB]}を入れ替えました`, 'info');
  } catch (e) {
    toast(tr`入れ替えられませんでした: ${e instanceof Error ? e.message : e}`);
  } finally {
    endMutation();
    refresh();
  }
}

/** Puts the tap of the copied binding into the long press of `ctrl`, in place of what was there. */
async function pasteIntoLongPress(inst, ctrl, copied) {
  stopRecording();
  leaveTypedField();
  flushAllTitleFields();
  const profileId = state.profile, key = `${ownerOf(inst)}/${ctrl.id}`;
  disposeTitleFields([key]);
  const queueKeys = [`${profileId}\0${key}`];
  const endMutation = beginBindingMutation(queueKeys);
  try {
    await enqueueBindingSave(queueKeys, async () => {
      const before = ownBindingsAt(profileId, [key]);
      if (!fitsLongPress(copied, before[key])) throw new Error(NO_LONGER_FITS);
      const updates = { [key]: withLongPress(before[key], copied) };
      await saveBindingBatch(profileId, updates, () => ['longPress']);
      markPasted(`${key}|longPress`, updates[key].longPressDraft ?? updates[key].longPress);
      recordBindingUndo(profileId, before, updates);
    });
    log(tr`${ctrl.label}の長押しに貼り付けました`, 'info');
  } catch (e) {
    toast(tr`長押しに貼り付けられませんでした: ${e instanceof Error ? e.message : e}`);
  } finally {
    endMutation();
    refresh();
  }
}

/** Right-click context menu on a control: Copy / Paste / Paste into the long press / Clear. */
function openControlContextMenu(x, y, inst, ctrl) {
  if (undoRunning) return; // it can go to another profile
  const profileId = state.profile;
  const isKnob = ctrl.kind === 'knob';
  const suffixes = isKnob ? [':cw', ':ccw'] : [''];
  const owner = ownerOf(inst);
  const keys = suffixes.map(s => `${owner}/${ctrl.id}${s}`);
  const hasBinding = keys.some(k => !!bindingOf(k));
  const canPaste = !!state.clipboard && state.clipboard.isKnob === isKnob;
  const copiedTap = canPaste && !isKnob ? structuredClone(state.clipboard.data['']) : null;
  // All of it or nothing: what was left out of a paste would not be noticed. The item is not greyed out, so that it can say why.
  const refusal = (bindings, isTapOnly = false) => {
    const sides = bindings.flatMap(b => [
      { label: b.label, press: b.pressDraft ?? b.press, icon: b.icon, iconImage: b.iconImage },
      ...(isTapOnly ? [] : [{ label: b.longLabel, press: b.longPressDraft ?? b.longPress, icon: b.longIcon, iconImage: b.longIconImage }]),
    ]);
    const text = menuPasteRefusal(sides.map(s => s.press), state.clipboard.from, profile());
    return text && { button: sentenceButton(sides.find(s => usesMenu(s.press))), text };
  };

  const items = [
    {
      label: tr('コピー'),
      disabled: !keys.some(k => bindingOf(k) && !isBindingEmpty(forElsewhere(bindingOf(k)))),
      action: async () => {
        // What was just taken out or set is still on its way to what is read here.
        await enqueueBindingSave.flushAll();
        const p = profiles().find(p => p.id === profileId);
        const data = {};
        suffixes.forEach((s, i) => {
          const b = p?.bindings[keys[i]];
          if (b) data[s] = forElsewhere(b);
        });
        if (Object.values(data).every(isBindingEmpty)) return;
        const from = p.id === 'common' ? null : { app: p.app ?? p.name, name: profileLabel(p) };
        state.clipboard = { isKnob, data, from };
        log(tr`${ctrl.label}をコピーしました`, 'info');
      },
    },
    {
      label: tr('貼り付け'),
      disabled: !canPaste,
      action: async () => {
        if (!state.clipboard) return;
        const no = refusal(Object.values(state.clipboard.data));
        if (no) { toast(no); return; }
        const clipData = structuredClone(state.clipboard.data);
        stopRecording();
        leaveTypedField();
        disposeTitleFields(keys);
        flushAllTitleFields();
        const queueKeys = suffixes.map(s => `${profileId}\0${owner}/${ctrl.id}${s}`);
        const endMutation = beginBindingMutation(queueKeys);
        try {
          await enqueueBindingSave(queueKeys, async () => {
            const updates = Object.fromEntries(keys.map((k, i) => [k, clipData[suffixes[i]] ?? null]));
            const before = ownBindingsAt(profileId, keys);
            await saveBindingBatch(profileId, updates);
            for (const [key, pasted] of Object.entries(updates)) {
              for (const slot of ['press', 'longPress']) markPasted(`${key}|${slot}`, pasted?.[`${slot}Draft`] ?? pasted?.[slot]);
            }
            recordBindingUndo(profileId, before, updates);
          });
          log(tr`${ctrl.label}に貼り付けました`, 'info');
        } catch (e) {
          toast(tr`貼り付けられませんでした: ${e}`);
        } finally {
          endMutation();
          refresh();
        }
      },
    },
    {
      label: tr('長押しに貼り付け'),
      disabled: isKnob || !fitsLongPress(copiedTap, bindingOf(keys[0])),
      action: () => {
        const no = refusal([copiedTap], true);
        if (no) { toast(no); return; }
        pasteIntoLongPress(inst, ctrl, copiedTap);
      },
    },
    { divider: true },
    {
      label: tr('すべてクリア'),
      disabled: !hasBinding,
      action: async () => {
        stopRecording();
        if (prefs.get('confirmClear', true)) {
          // A knob has a mark for each way: none of them stands for all of it.
          const b = isKnob ? null : bindingOf(keys[0]);
          const marked = b?.icon || b?.iconImage ? b : { icon: b?.longIcon, iconImage: b?.longIconImage };
          const ok = await askConfirm(
            tr('すべてクリア'),
            { button: { name: ctrl.label, icon: marked?.icon, iconImage: marked?.iconImage }, text: tr('の設定をすべてクリアしますか？') },
            tr('すべてクリア'),
            // It can be taken back with ⌘Z, so the button that goes on is the main one.
            { skippable: true, okIsMain: true },
          );
          if (!ok) return;
          if ($('#confirm-skip')?.checked) prefs.set('confirmClear', false);
        }
        if (state.profile !== profileId) return;
        leaveTypedField();
        disposeTitleFields(keys);
        flushAllTitleFields();
        const queueKeys = keys.map(k => `${profileId}\0${k}`);
        const endMutation = beginBindingMutation(queueKeys);
        try {
          await enqueueBindingSave(queueKeys, async () => {
            const updates = Object.fromEntries(keys.map(k => [k, null]));
            const before = ownBindingsAt(profileId, keys);
            await saveBindingBatch(profileId, updates);
            recordBindingUndo(profileId, before, updates);
          });
          log(tr`${ctrl.label}の設定をすべてクリアしました`, 'info');
        } catch (e) {
          toast(String(e));
        } finally {
          endMutation();
          refresh();
        }
      },
    },
  ];
  const menu = $('#menu');
  menu.hidden = true;
  // A zero-size anchor at the pointer; openMenu keeps the menu inside the window (flips up, scrolls).
  const dummyAnchor = { id: `ctx-${ctrl.id}`, getBoundingClientRect: () => ({ left: x, top: y - 4, bottom: y - 4 }) };
  openMenu(dummyAnchor, items);
}

// ---------- list of assignments (left column, opens and closes) ----------

const prefs = {
  get(key, fallback) { try { const v = localStorage.getItem('padkey.' + key); return v === null ? fallback : JSON.parse(v); } catch { return fallback; } },
  set(key, value) { try { localStorage.setItem('padkey.' + key, JSON.stringify(value)); } catch { /* not kept; fine */ } },
};

/** The music service chosen last; the next song starts there. */
const musicService = { get: () => prefs.get('musicService', null), set: id => prefs.set('musicService', id) };

function transferPreferences() {
  function read(key, fallback) {
    try {
      const value = JSON.parse(localStorage.getItem(`padkey.${key}`));
      return typeof value === typeof fallback ? value : fallback;
    } catch {
      return fallback;
    }
  }
  const volume = soundVolume;
  return {
    soundVolume: volume >= 0 && volume <= 100 ? volume : 50,
    confirmClear: read('confirmClear', true),
  };
}

const soundFailed = err => log(tr`効果音を再生できませんでした: ${err}`, 'error');
let soundVolume = 50;
const setVolume = volume => {
  soundVolume = volume;
  if (tauri) return tauri.core.invoke('set_sound_volume', { volume });
  sounds.setLevel();
};
const sounds = tauri ? {
  preview: id => tauri.core.invoke('preview_sound', { id }),
  endPreview: () => tauri.core.invoke('preview_sound', { id: null }).catch(soundFailed),
} : soundPlayer({
  context: () => new AudioContext({ latencyHint: 'interactive' }),
  load: async file => (await fetch(`sounds/${file}`)).arrayBuffer(),
  volume: () => soundVolume,
});

// The volume is set by ear, so its slider lets the sound go on.
// The "試す" of a sound toggles it itself (12-21).
document.addEventListener('pointerdown', e => { if (!e.target.closest?.('.sound-chip, .sound-volume, .try-sound')) sounds.endPreview(); }, true);
window.addEventListener('blur', () => sounds.endPreview());

/** Classifies a control into its physical section on the unit (for grouping in the left list). */
function controlSection(c) {
  if (c.kind === 'knob') return { id: 'knobs', label: tr('ノブ'), color: 'var(--md-on-surface-variant)' };
  if (c.kind === 'button') {
    if (c.w > c.h * 1.3) return { id: 'left-buttons', label: tr('上部 左2ボタン'), color: 'var(--md-on-surface-variant)' };
    return { id: 'grid-buttons', label: tr('上部12ボタン'), color: 'var(--md-on-surface-variant)' };
  }
  if (c.kind === 'key') return { id: 'keys', label: tr('鍵盤ボタン'), color: 'var(--md-on-surface-variant)' };
  if (c.kind === 'pad') return { id: 'pads', label: tr('パッド'), color: 'var(--md-on-surface-variant)' };
  return { id: 'other', label: tr('その他'), color: 'var(--md-outline)' };
}

/** Mini SVG icon for a section header showing the physical cluster shape. */
function sectionMiniSvg(sectionId) {
  switch (sectionId) {
    case 'knobs':
      return '<svg viewBox="0 0 16 14" width="16" height="14" aria-hidden="true"><circle cx="8" cy="7" r="5" fill="none" stroke="currentColor" stroke-width="1.5"/><line x1="8" y1="7" x2="8" y2="2.6" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/></svg>';
    case 'left-buttons':
      return '<svg viewBox="0 0 28 14" width="28" height="14" aria-hidden="true"><rect x="1.5" y="3.5" width="11" height="7" rx="2" fill="none" stroke="currentColor" stroke-width="1.5"/><rect x="15.5" y="3.5" width="11" height="7" rx="2" fill="none" stroke="currentColor" stroke-width="1.5"/></svg>';
    case 'grid-buttons':
      return '<svg viewBox="0 0 28 14" width="28" height="14" aria-hidden="true">'
        + [0, 1, 2, 3, 4, 5].map(i => `<rect x="${2 + i * 4.2}" y="2" width="3" height="4" rx=".8" fill="currentColor" opacity=".85"/><rect x="${2 + i * 4.2}" y="8" width="3" height="4" rx=".8" fill="currentColor" opacity=".85"/>`).join('')
        + '</svg>';
    case 'keys':
      return '<svg viewBox="0 0 18 14" width="18" height="14" aria-hidden="true"><rect x="3" y="1.5" width="4.2" height="11" rx="2.1" fill="none" stroke="currentColor" stroke-width="1.4"/><rect x="10.8" y="1.5" width="4.2" height="11" rx="2.1" fill="none" stroke="currentColor" stroke-width="1.4"/></svg>';
    case 'pads':
      return '<svg viewBox="0 0 20 14" width="20" height="14" aria-hidden="true">'
        + [0, 1].flatMap(r => [0, 1].map(c => `<rect x="${4 + c * 6.5}" y="${1.5 + r * 6}" width="5" height="5" rx="1" fill="none" stroke="currentColor" stroke-width="1.3"/>`)).join('')
        + '</svg>';
    default:
      return '';
  }
}

/**
 * TourBox Console-style shape icon drawn at the left of each row, matching the control's actual
 * geometry (round knob, wide rectangle for OCT-/+, square for the 12 buttons,
 * vertical capsule for piano keys, large square for pads).
 */
function controlShapeSvg(c, isLong = false) {
  if (c.kind === 'knob') {
    return '<svg class="al-shape" viewBox="0 0 24 20" width="24" height="20" aria-hidden="true"><circle cx="12" cy="10" r="6" fill="currentColor" fill-opacity=".16" stroke="currentColor" stroke-width="1.6"/><line x1="12" y1="10" x2="12" y2="5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/></svg>';
  }
  if (c.kind === 'button' && c.w > c.h * 1.3) {
    // Wide rectangular button (OCT- / OCT+)
    const split = isLong
      ? '<rect x="5.5" y="10" width="13" height="4.5" rx="1.5" fill="currentColor" opacity=".38"/><line x1="5.5" y1="10" x2="18.5" y2="10" stroke="currentColor" stroke-width="1" opacity=".7"/>'
      : '<rect x="5.5" y="5.5" width="13" height="9" rx="2.5" fill="currentColor" opacity=".16"/>';
    return `<svg class="al-shape" viewBox="0 0 24 20" width="24" height="20" aria-hidden="true">${split}<rect x="5.5" y="5.5" width="13" height="9" rx="2.5" fill="none" stroke="currentColor" stroke-width="1.6"/></svg>`;
  }
  if (c.kind === 'button') {
    // Square button (the 12-button cluster)
    const split = isLong
      ? '<rect x="5.5" y="10" width="13" height="6.5" rx="1.5" fill="currentColor" opacity=".38"/><line x1="5.5" y1="10" x2="18.5" y2="10" stroke="currentColor" stroke-width="1" opacity=".7"/>'
      : '<rect x="5.5" y="3.5" width="13" height="13" rx="2.5" fill="currentColor" opacity=".16"/>';
    return `<svg class="al-shape" viewBox="0 0 24 20" width="24" height="20" aria-hidden="true">${split}<rect x="5.5" y="3.5" width="13" height="13" rx="2.5" fill="none" stroke="currentColor" stroke-width="1.6"/></svg>`;
  }
  if (c.kind === 'key') {
    // Vertical capsule key: one look for all of them, as on the unit, where sharps do not stand out
    const split = isLong
      ? '<rect x="7.5" y="10" width="9" height="8" rx="3.5" fill="currentColor" opacity=".42"/><line x1="7.5" y1="10" x2="16.5" y2="10" stroke="currentColor" stroke-width="1" opacity=".7"/>'
      : `<rect x="7.5" y="2" width="9" height="16" rx="4.5" fill="currentColor" opacity=".14"/>`;
    return `<svg class="al-shape" viewBox="0 0 24 20" width="24" height="20" aria-hidden="true">${split}<rect x="7.5" y="2" width="9" height="16" rx="4.5" fill="none" stroke="currentColor" stroke-width="1.6"/></svg>`;
  }
  if (c.kind === 'pad') {
    // Drum pad (crisp square)
    const split = isLong
      ? '<rect x="5.5" y="10" width="13" height="6.5" rx="1" fill="currentColor" opacity=".38"/><line x1="5.5" y1="10" x2="18.5" y2="10" stroke="currentColor" stroke-width="1" opacity=".7"/>'
      : '<rect x="5.5" y="3.5" width="13" height="13" rx="1.8" fill="currentColor" opacity=".16"/>';
    return `<svg class="al-shape" viewBox="0 0 24 20" width="24" height="20" aria-hidden="true">${split}<rect x="5.5" y="3.5" width="13" height="13" rx="1.8" fill="none" stroke="currentColor" stroke-width="1.6"/></svg>`;
  }
  return '';
}

/** The name in the list only has to tell the controls apart: four letters at most, "PLAY/STOP" becomes "PLAY" (the full one is in the tooltip). */
const shortControlName = label => {
  const head = label.split('/')[0].trim();
  return label.length > 6 && head && head !== label ? head.slice(0, 4) : label;
};

/** A knob's name in at most four letters a line, so its assignment gets the width (the full one is in the tooltip). */
const KNOB_SHORT_NAMES = { ALGORITHM: 'ALGO', PRESETS: 'PRE', SELECT: 'SEL' };
const knobNameLines = label => {
  const numbered = label.match(/^(.*\D)\s*(\d+)$/); // "KNOB1" -> "KNOB" + "1"
  if (numbered) return [numbered[1].trim(), numbered[2]];
  return [Object.hasOwn(KNOB_SHORT_NAMES, label) ? KNOB_SHORT_NAMES[label] : label];
};

/** What a button types can be private: once it has a name, the list does not show the text. */
const listText = (action, title) => (action?.type === 'text' && title ? tr('テキスト') : actionText(action));

/** One row per assignment of the shown device; a long press goes under the name of its control. */
function listRows(inst, layout) {
  const rows = [];
  for (const c of controlsForList(layout.controls)) {
    if (c.inactive) continue;
    const section = controlSection(c);
    const keys = c.kind === 'knob' ? [[':cw', ' ↻'], [':ccw', ' ↺']] : [['', '']];
    for (const [suffix, arrow] of keys) {
      const fullKey = `${ownerOf(inst)}/${c.id}${suffix}`;
      const b = bindingOf(fullKey);
      if (!b) continue;
      const name = (c.label ?? c.id) + arrow;
      const iconImage = resolveIconImage(b.iconImage);
      const icon = !iconImage && b.icon && Object.hasOwn(ICONS, b.icon) ? b.icon : null;
      const longIconImage = resolveIconImage(b.longIconImage);
      const longIcon = !longIconImage && b.longIcon && Object.hasOwn(ICONS, b.longIcon) ? b.longIcon : null;
      const hasTap = !!(b.press || b.label || icon || iconImage);
      const hasLong = !!(b.longPress || b.longLabel || longIcon || longIconImage);
      if (hasTap) rows.push({ control: c, section, suffix, isLong: false, name, title: b.label ?? '', sum: listText(b.press, b.label), long: false, icon, iconImage });
      // A long press goes indented under its tap row; with no tap it stands on its own row.
      if (hasLong) rows.push({ control: c, section, suffix, isLong: true, name: hasTap ? tr('長押し') : tr`${name} 長押し`, title: b.longLabel ?? '', sum: listText(b.longPress, b.longLabel), long: hasTap, parent: name, icon: longIcon, iconImage: longIconImage });
    }
  }
  return rows;
}

function renderList() {
  const pane = $('#list-pane');
  if (!pane || pane.hidden) return;
  const ul = $('#assign-list');
  const inst = shown();
  const layout = inst && state.layouts[inst.layout];
  const rows = layout ? listRows(inst, layout) : [];
  if (!layout) {
    const li = document.createElement('li');
    li.className = 'al-empty';
    li.textContent = inst ? tr('未設定') : tr('デバイスなし');
    ul.replaceChildren(li);
    return;
  }
  const elements = [];
  let lastSectionId = null;
  let lastItemLi = null;
  let lastControlId = null;
  let lastPadY = null;
  let lastControl = null;
  const padRowLine = () => {
    const line = document.createElement('li');
    line.className = 'al-line';
    line.setAttribute('aria-hidden', 'true');
    return line;
  };
  const startSection = section => {
    if (lastItemLi && hasVentBetween(layout, lastControl, null)) lastItemLi.classList.add('vent-after');
    lastSectionId = section.id;
    lastItemLi = null;
    lastControlId = null;
    const header = document.createElement('li');
    header.className = 'al-group';
    header.style.setProperty('--g', section.color);
    const iconWrap = document.createElement('span');
    iconWrap.className = 'al-group-icon';
    iconWrap.innerHTML = sectionMiniSvg(section.id);
    const labelSpan = document.createElement('span');
    labelSpan.className = 'al-group-label';
    labelSpan.textContent = section.label;
    header.append(iconWrap, labelSpan);
    elements.push(header);
  };
  // Every section, and every row of pads, has its place from the start: with nothing assigned it is an open space.
  const slots = [];
  for (const c of controlsForList(layout.controls)) {
    const slot = { section: controlSection(c), padY: c.kind === 'pad' ? c.y : null };
    if (!c.inactive && !slots.some(s => s.section.id === slot.section.id && s.padY === slot.padY)) slots.push(slot);
  }
  /** Opens the places up to the one of this control, or all that are left. */
  const openSlots = control => {
    while (slots.length) {
      const { section, padY } = slots.shift();
      if (section.id !== lastSectionId) startSection(section);
      if (padY !== null) {
        // A thin line under each row of pads on the unit (1-4, 5-8, ...).
        if (lastPadY !== null) elements.push(padRowLine());
        lastPadY = padY;
      }
      if (control && controlSection(control).id === section.id && (padY === null || control.y === padY)) return;
      const space = document.createElement('li');
      space.className = 'al-space';
      space.setAttribute('aria-hidden', 'true');
      elements.push(space);
    }
  };
  for (const r of rows) {
    if (r.section.id !== lastSectionId || (r.control.kind === 'pad' && r.control.y !== lastPadY)) openSlots(r.control);

    const row = document.createElement('div');
    row.className = 'al-row' + (r.long ? ' long' : '');

    const shapeWrap = document.createElement('span');
    shapeWrap.className = 'al-shape-wrap';
    // A long press under its own tap has no shape: the empty space sets it under the name.
    if (!r.long) shapeWrap.innerHTML = controlShapeSvg(r.control, r.isLong);

    const name = document.createElement('span');
    name.className = 'al-name';
    const short = shortControlName(r.control.label ?? r.control.id);
    name.textContent = r.long ? r.name : short;

    const what = document.createElement('span');
    what.className = 'al-what';
    const title = r.title || (r.icon || r.iconImage || r.sum ? '' : '—');
    if (title) {
      const t = document.createElement('span');
      t.textContent = title;
      what.append(t);
    }
    if (r.iconImage) {
      const img = document.createElement('img');
      img.className = 'al-icon al-icon-img';
      img.src = r.iconImage;
      img.alt = '';
      what.prepend(img);
    } else if (r.icon) {
      const ic = iconSvg(r.icon, 13);
      ic.classList.add('al-icon');
      what.prepend(ic);
    }
    if (r.sum && r.title !== r.sum) {
      const sum = document.createElement('span');
      sum.className = 'al-sum' + (r.title ? '' : ' solo');
      sum.textContent = r.sum;
      what.append(sum);
    }
    row.title = `${r.long ? tr`${r.parent} 長押し` : r.name}: ${[r.title, r.sum].filter(Boolean).join(' / ')}`;
    const isKnob = r.control.kind === 'knob';
    if (r.isLong && !r.long && !isKnob) {
      // Only a long press is set: the name column keeps the control's name.
      const lg = document.createElement('span');
      lg.className = 'al-long';
      lg.textContent = tr('長押し');
      what.prepend(lg);
    }
    if (isKnob) {
      // Both turns share one knob and one name; each row starts with its direction.
      const dir = document.createElement('span');
      dir.className = 'al-dir';
      const turn = r.suffix === ':cw' ? '↻' : '↺';
      dir.textContent = r.isLong ? tr`${turn} 長押し` : turn;
      row.className = 'al-row turn';
      row.append(dir, what);
      name.replaceChildren(...knobNameLines(r.control.label ?? r.control.id).map(line => {
        const part = document.createElement('span');
        part.textContent = line;
        return part;
      }));
    } else {
      row.append(shapeWrap, name, what);
    }

    // If this row belongs to the same physical control as the immediately preceding row
    // (a button's long-press row or a knob's left-turn row), place it inside the same bordered box.
    if (lastItemLi && lastControlId === r.control.id) {
      if (isKnob) {
        lastItemLi.querySelector('.al-turns').append(row);
      } else {
        lastItemLi.append(row);
      }
      continue;
    }

    // Air vents of the silicone: a dot in the gap where the unit has one. It hangs on the row before
    // the gap, so it stays on an earlier control when the one next to the vent has no binding.
    if (lastItemLi) {
      const newRow = r.control.kind === 'button' && lastControl.y !== r.control.y;
      if (hasVentBetween(layout, lastControl, newRow ? null : r.control)) lastItemLi.classList.add('vent-after');
      // The 12 buttons are two rows on the unit: a thin line where the lower one starts.
      if (newRow) elements.push(padRowLine());
    }

    const li = document.createElement('li');
    li.className = 'al-item' + (r.control.kind === 'key' ? ' al-key' : '');
    li.dataset.control = r.control.id;
    li.style.setProperty('--g', r.section.color);
    if (isKnob) {
      const turns = document.createElement('div');
      turns.className = 'al-turns';
      turns.append(row);
      li.classList.add('al-knob');
      li.append(shapeWrap, name, turns);
    } else {
      li.append(row);
    }
    li.addEventListener('click', () => { if (state.selectedControl !== r.control.id) selectControl(r.control.id); });
    elements.push(li);
    lastItemLi = li;
    lastControlId = r.control.id;
    lastControl = r.control;
  }
  if (lastItemLi && hasVentBetween(layout, lastControl, null)) lastItemLi.classList.add('vent-after');
  openSlots(null);
  if (lastPadY !== null) elements.push(padRowLine());
  ul.replaceChildren(...elements);
  markSelected();
}

function setListOpen(open, { remember = true } = {}) {
  $('#list-pane').hidden = !open;
  $('#workspace').classList.toggle('list-open', open);
  document.body.classList.toggle('list-open', open);
  // One button in the app bar for both, so nothing covers the list and it is always in the same row.
  const toggle = $('#list-toggle');
  toggle.setAttribute('aria-pressed', String(open));
  toggle.title = open ? tr('アクション一覧を閉じる') : tr('アクション一覧を開く');
  toggle.setAttribute('aria-label', toggle.title);
  if (remember) prefs.set('listOpen', open);
  renderList();
}

function setupList() {
  $('#list-toggle').addEventListener('click', () => setListOpen($('#list-pane').hidden));
  setListOpen(!!prefs.get('listOpen', false));
}

function selectControl(id) {
  if (state.selectedControl === id) return;
  stopRecording();
  state.selectedControl = id;
  markSelected();
  renderInspector();
  showSelected();
}

/** Another control was selected: its row in the list, and the top of its settings. */
function showSelected() {
  $('#list-pane .al-item.selected')?.scrollIntoView({ block: 'nearest' });
  $('#inspector').scrollTop = 0;
}

/**
 * Pressing a control on the unit opens its assignment: switches to that device and selects the
 * control. Not while a shortcut is being recorded or a text field is being typed in, so the
 * edit in progress is not lost.
 */
function jumpTo(instanceId, controlId) {
  if (state.recording) return;
  if (document.activeElement?.matches('input, textarea')) return;
  if (instanceId !== state.shownId) {
    state.shownId = instanceId;
    state.userPicked = true;
    state.selectedControl = controlId;
    refresh();
    showSelected();
    return;
  }
  if (state.selectedControl === controlId) return;
  state.selectedControl = controlId;
  markSelected();
  renderInspector();
  showSelected();
}

function markSelected() {
  document.querySelectorAll('.selected[data-control], .selected[data-ring-for]').forEach(e => e.classList.remove('selected'));
  if (!state.selectedControl) return;
  const esc = CSS.escape(state.selectedControl);
  document.querySelectorAll(`[data-control="${esc}"], [data-ring-for="${esc}"]`).forEach(e => e.classList.add('selected'));
}

/** The control the panel was last drawn for. */
let inspectedControl = null;

/** `keepTyped`: false when what is being typed belonged to settings that are gone. */
function renderInspector({ keepTyped = true } = {}) {
  if (leavingField) { inspectorRenderDeferred = true; return; }
  if (keepTyped) leaveTypedField();
  // Windows tells of the change when the field is taken away.
  else typedField()?.addEventListener('change', e => e.stopImmediatePropagation(), { capture: true });
  inspectorRenderDeferred = false;
  // The ⋯ menu belongs to the control being redrawn.
  if (/^type-more-/.test($('#menu').dataset.anchor ?? '')) closeMenu();
  stopRecording();
  flushAllTitleFields({ includeComposing: false });
  disposeTitleFields();
  activeTitleHl = null;
  const box = $('#inspector');
  box.replaceChildren();
  if (!state.trusted) box.append(permissionCard());
  const inst = shown();
  const layout = inst && state.layouts[inst.layout];
  const c = layout?.controls.find(x => x.id === state.selectedControl);
  const owner = inst && ownerOf(inst);
  // Drop empty drafts once another control is shown.
  const here = inst && c ? `${owner}/${c.id}` : null;
  const inspected = here && `${state.profile}\0${here}`;
  if (inspected !== inspectedControl) {
    endFreshSteps();
    forgetPutRight();
  }
  inspectedControl = inspected;
  for (const [k, d] of state.drafts) {
    if (!d?.type && !(here && (k.startsWith(`${here}|`) || k.startsWith(`${here}:`)))) state.drafts.delete(k);
  }
  if (!c) return;
  const head = document.createElement('div');
  head.className = 'insp-head ' + c.kind;
  head.innerHTML = '<span class="insp-shape" role="img"></span><span class="insp-name"></span>';
  head.querySelector('.insp-shape').innerHTML = controlShapeSvg(c);
  head.querySelector('.insp-shape').setAttribute('aria-label', KIND_NAMES[c.kind] ?? c.kind);
  head.querySelector('.insp-name').textContent = c.label;
  box.append(head);

  if (c.id === MASTER) {
    box.append(masterEditor(state.config?.masterSwitch, chooseMasterSwitch, resolveDeviceTheme(inst.layout, inst.color)?.body, prefs.get('master.kept', null), lcd.strips));
    return;
  }
  for (const n of controlNotes(c, inst.shift)) {
    const key = `${owner}/${n.dir ? `${c.id}:${n.dir}` : c.id}`;
    const card = slotEditor(key, n, c.kind === 'knob');
    // On the line between "右に回す" and "左に回す": swap the two directions (owner 11-28).
    if (n.dir === 'ccw') card.prepend(knobSwapButton(`${owner}/${c.id}:cw`, key));
    box.append(card);
  }
}

/** The picture turns with the knob in the hand. */
function followMaster(turn) {
  state.masterTurn = turn;
  if (turn == null) masterSeen = null; // what is told next is where it is, not a turn
  // Drawn again when it is not known any more.
  if (turn == null && lcd.master) renderStage();
  else turnMaster($('#board svg'), turn);
}

/** What the MASTER knob sets from now on. */
async function chooseMasterSwitch(what) {
  const before = state.config?.masterSwitch ?? MASTER_FIRST;
  try {
    state.config = await backend.setMasterSwitch(what);
    if (what === MASTER_NONE && before !== what) prefs.set('master.kept', before);
  } catch (e) {
    toast(String(e));
  }
  renderStage();
  if (state.selectedControl === MASTER) renderInspector();
}

/** Swaps the right-turn and left-turn bindings of a knob, for when they were set the wrong way round. */
function knobSwapButton(cwKey, ccwKey) {
  const btn = document.createElement('button');
  btn.className = 'knob-swap';
  btn.title = tr('右に回すと左に回すを入れ替える');
  btn.setAttribute('aria-label', tr('右に回すと左に回すを入れ替える'));
  btn.innerHTML = '<svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true"><path d="M7 3 3 7h3v8h2V7h3L7 3zm10 18 4-4h-3V9h-2v8h-3l4 4z"/></svg>';
  const cw = bindingOf(cwKey), ccw = bindingOf(ccwKey);
  btn.disabled = !cw && !ccw;
  btn.addEventListener('click', async () => {
    btn.disabled = true;
    const profileId = state.profile;
    stopRecording();
    flushAllTitleFields();
    disposeTitleFields([cwKey, ccwKey]);
    const queueKeys = [`${profileId}\0${cwKey}`, `${profileId}\0${ccwKey}`];
    const endMutation = beginBindingMutation(queueKeys);
    try {
      await enqueueBindingSave(queueKeys, async () => {
        const prof = profiles().find(p => p.id === profileId);
        const curCw = prof?.bindings[cwKey] ?? null;
        const curCcw = prof?.bindings[ccwKey] ?? null;
        const updates = { [cwKey]: curCcw, [ccwKey]: curCw };
        const before = ownBindingsAt(profileId, [cwKey, ccwKey]);
        await saveBindingBatch(profileId, updates);
        recordBindingUndo(profileId, before, updates);
      });
      log(tr`${describeControl(cwKey)}の右と左を入れ替えました`, 'info');
    } catch (e) {
      toast(tr`入れ替えられませんでした: ${e}`);
    } finally {
      endMutation();
      renderStage();
      renderList();
      renderInspector();
    }
  });
  return btn;
}

/** Editor for one binding key: display name, the press action and (not for knobs) the long press. */
function slotEditor(key, n, isKnob) {
  const profileId = state.profile;
  const scopeKey = `${profileId}\0${key}`;
  const capturedVersion = bindingMutationGuard.versionOf(scopeKey);
  const saveHere = (binding, clearDraftKey = null, opts = undefined) => {
    if (!bindingMutationGuard.canSave(scopeKey, capturedVersion)) return Promise.resolve();
    return save(key, binding, profileId, clearDraftKey, opts);
  };
  const latestBindingFor = () => profiles().find(p => p.id === profileId)?.bindings[key] ?? {};
  const tapDraft = pendingTitleDrafts.get(`${profileId}\0${key}|tap`);
  const longDraft = pendingTitleDrafts.get(`${profileId}\0${key}|long`);
  const b = {
    ...latestBindingFor(),
    ...(tapDraft ? {
      label: tapDraft.label,
      highlight: tapDraft.highlight,
      highlightStart: tapDraft.highlightStart,
      highlightEnd: tapDraft.highlightEnd,
    } : {}),
    ...(longDraft ? {
      longLabel: longDraft.label,
      longHighlight: longDraft.highlight,
      longHighlightStart: longDraft.highlightStart,
      longHighlightEnd: longDraft.highlightEnd,
    } : {}),
  };
  const card = document.createElement('section');
  card.className = 'slot';
  const title = n.dir === 'cw' ? tr('右に回す') : n.dir === 'ccw' ? tr('左に回す') : null;
  if (title) {
    const h = document.createElement('div');
    h.className = 'slot-title';
    h.textContent = title;
    card.append(h);
  }

  const saveTapTitle = (v, opts) => {
    const draftKey = `${profileId}\0${key}|tap`;
    const token = {
      label: v.label,
      highlight: v.highlight,
      highlightStart: Number.isInteger(v.highlightStart) ? v.highlightStart : undefined,
      highlightEnd: Number.isInteger(v.highlightEnd) ? v.highlightEnd : undefined,
    };
    pendingTitleDrafts.set(draftKey, token);
    return saveHere(() => ({
      ...latestBindingFor(),
      ...token,
    }), null, { ...opts, part: 'title', whole: true }).finally(() => {
      if (pendingTitleDrafts.get(draftKey) === token) pendingTitleDrafts.delete(draftKey);
    });
  };

  {
    // Title with the icon button joined to its start; on a button the icon shows above the title,
    // on a knob at the start of its line.
    const row = document.createElement('div');
    row.className = 'title-row';
    const { field, closePicker } = titleField({
      pickerKey: `${key}|tap`,
      value: b.label,
      highlight: b.highlight,
      highlightStart: b.highlightStart,
      highlightEnd: b.highlightEnd,
      hasIcon: !!(b.icon || b.iconImage),
      onSave: saveTapTitle,
      onEmpty: () => saveHere(() => ({
        ...latestBindingFor(),
        label: undefined,
        highlight: undefined,
        highlightStart: undefined,
        highlightEnd: undefined,
        icon: undefined,
        iconImage: undefined,
      }), null, { part: ['title', 'icon'], whole: true, canUndo: true }),
    });
    const { button, picker } = iconPicker(b.icon, b.iconImage, (v, opts) => saveHere(() => ({
      ...latestBindingFor(),
      icon: v.icon,
      iconImage: v.iconImage,
    }), null, { ...opts, part: 'icon', whole: true }));
    button.addEventListener('click', () => {
      if (!picker.hidden) closePicker();
    });
    row.append(button, field);
    card.append(row, picker);
  }

  card.append(actionEditor({
    key, which: 'press',
    action: b.press,
    savedAction: () => latestBindingFor().press,
    draft: b.pressDraft,
    savedDraft: () => latestBindingFor().pressDraft,
    allowHold: !isKnob && !b.longPress && !b.longPressDraft,
    onChange: (a, dk, canUndo, settled, left) => {
      const next = actionToSave(a, dk ? state.drafts.get(dk) : undefined);
      return saveHere(() => {
        const latest = latestBindingFor();
        const made = next(savedForm(latest, 'press'));
        return { ...latest, press: bare(made), pressDraft: left === undefined ? unfinished(made) : left ?? undefined };
      }, dk, { part: 'press', whole: typeof a !== 'function' || a.whole, sets: a?.sets, canUndo, settled });
    },
  }));

  if (!isKnob) {
    // Folded at first; open when a long press is set or being set, or the user opened it.
    const fold = document.createElement('details');
    fold.className = 'long-fold';
    fold.open = !!b.longPress || !!b.longLabel || !!b.longIcon || !!b.longIconImage || !!b.longHighlight || !!b.longPressDraft || state.drafts.has(`${key}|longPress`) || state.openLong.has(key);
    const summary = document.createElement('summary');
    // Folded, nothing is set yet, so it reads as something to add.
    summary.innerHTML = '<svg class="long-add" viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 8v8M8 12h8"/></svg><span class="long-add">' + tr('長押しも設定') + '</span>'
      + '<span class="long-set">' + tr('長押し設定') + '</span>';
    fold.append(summary);
    // Once open it is a heading: the × beside it is what takes the long press away.
    summary.addEventListener('click', e => {
      if (fold.open) e.preventDefault();
      // The `toggle` comes late: a text left by this same click is saved and drawn again before it.
      else state.openLong.add(key);
    });
    fold.addEventListener('toggle', () => {
      if (fold.open) state.openLong.add(key); else state.openLong.delete(key);
    });
    const longDisabled = !!b.press?.hold;
    const longRow = document.createElement('div');
    longRow.className = 'title-row' + (longDisabled ? ' is-disabled' : '');
    const { field: longTitle, closePicker: closeLongPicker } = titleField({
      pickerKey: `${key}|long`,
      value: b.longLabel,
      highlight: b.longHighlight,
      highlightStart: b.longHighlightStart,
      highlightEnd: b.longHighlightEnd,
      disabled: longDisabled,
      hasIcon: !!(b.longIcon || b.longIconImage),
      onEmpty: () => saveHere(() => ({
        ...latestBindingFor(),
        longLabel: undefined,
        longHighlight: undefined,
        longHighlightStart: undefined,
        longHighlightEnd: undefined,
        longIcon: undefined,
        longIconImage: undefined,
      }), null, { part: ['long.title', 'long.icon'], whole: true, canUndo: true }),
      onSave: (v, opts) => {
        const draftKey = `${profileId}\0${key}|long`;
        const token = {
          label: v.label,
          highlight: v.highlight,
          highlightStart: Number.isInteger(v.highlightStart) ? v.highlightStart : undefined,
          highlightEnd: Number.isInteger(v.highlightEnd) ? v.highlightEnd : undefined,
        };
        pendingTitleDrafts.set(draftKey, token);
        return saveHere(() => ({
          ...latestBindingFor(),
          longLabel: token.label,
          longHighlight: token.highlight,
          longHighlightStart: token.highlightStart,
          longHighlightEnd: token.highlightEnd,
        }), null, { ...opts, part: 'long.title', whole: true }).finally(() => {
          if (pendingTitleDrafts.get(draftKey) === token) pendingTitleDrafts.delete(draftKey);
        });
      },
    });
    const { button: longIconBtn, picker: longIconPicker } = iconPicker(b.longIcon, b.longIconImage, (v, opts) => saveHere(() => ({
      ...latestBindingFor(),
      longIcon: v.icon,
      longIconImage: v.iconImage,
    }), null, { ...opts, part: 'long.icon', whole: true }));
    longIconBtn.disabled = longDisabled;
    longIconBtn.addEventListener('click', () => {
      if (!longIconPicker.hidden) closeLongPicker();
    });
    longRow.append(longIconBtn, longTitle);
    fold.append(longRow, longIconPicker);
    const editor = actionEditor({
      key, which: 'longPress',
      action: b.longPress,
      savedAction: () => latestBindingFor().longPress,
      draft: b.longPressDraft,
      savedDraft: () => latestBindingFor().longPressDraft,
      allowHold: false,
      disabled: longDisabled ? tr('短押しのアクションが「入力し続ける」なので、長押しは使用できません') : null,
      onChange: (a, dk, canUndo, settled, left) => {
        const next = actionToSave(a, dk ? state.drafts.get(dk) : undefined);
        return saveHere(() => {
          const latest = latestBindingFor();
          const made = next(savedForm(latest, 'longPress'));
          return { ...latest, longPress: bare(made), longPressDraft: left === undefined ? unfinished(made) : left ?? undefined };
        }, dk, { part: 'long.press', whole: typeof a !== 'function' || a.whole, sets: a?.sets, canUndo, settled });
      },
    });
    fold.append(editor);
    const wrap = document.createElement('div');
    wrap.className = 'long-wrap';
    wrap.append(fold);
    const longDraft = `${key}|longPress`;
    const clear = iconButton(ICON_CLOSE, tr('長押しをクリア'), async () => {
      stopRecording();
      // A title typed just now counts too.
      flushAllTitleFields({ includeComposing: true });
      await enqueueBindingSave.flushAll();
      const saved = hasLongPress(latestBindingFor());
      if (saved && !await confirmClear(tr('長押しをクリア'), tr('長押しの設定をクリアしますか？'))) return;
      state.openLong.delete(key);
      if (!saved) { state.drafts.delete(longDraft); renderInspector(); return; }
      await takeOut(scopeKey, () => (
        saveHere(() => ({ ...latestBindingFor(), ...Object.fromEntries(LONG_FIELDS.map(f => [f, undefined])) }), longDraft, { part: 'long', whole: true })));
    });
    // There from the moment the part is opened; folded, only when something is set.
    const showClear = () => { clear.hidden = !(fold.open && !longDisabled) && !hasLongPress(b) && !state.drafts.has(longDraft); };
    fold.addEventListener('toggle', showClear);
    showClear();
    wrap.append(clear);
    card.append(wrap);
  }
  return card;
}

/**
 * Saves with `write` what a × takes out. The panel is still drawn with it until then, and a field used there would put
 * it back: the panel waits, and what is drawn now saves nothing any more.
 */
async function takeOut(queueKey, write) {
  const saved = write();
  const endMutation = beginBindingMutation([queueKey]);
  try {
    await saved;
  } finally {
    endMutation();
    renderInspector();
  }
}

/** Asks before something saved is removed, unless the user turned that off. */
async function confirmClear(title, message) {
  if (!prefs.get('confirmClear', true)) return true;
  if (!await askConfirm(title, message, tr('クリア'), { skippable: true, okIsMain: true })) return false;
  if ($('#confirm-skip')?.checked) prefs.set('confirmClear', false);
  return true;
}
const RECENT_HIGHLIGHT_MAX = 6;

function getRecentHighlightColors() {
  const raw = prefs.get('recentHighlightColors', []);
  if (!Array.isArray(raw)) return [];
  return raw.filter(c => isHexColor(c)).map(c => c.trim().toUpperCase()).slice(0, RECENT_HIGHLIGHT_MAX);
}

function pushRecentHighlightColor(hex) {
  if (!isHexColor(hex)) return;
  const norm = hex.trim().toUpperCase();
  const next = [norm, ...getRecentHighlightColors().filter(c => c !== norm)].slice(0, RECENT_HIGHLIGHT_MAX);
  prefs.set('recentHighlightColors', next);
}

let activeTitleHl = null;
let inspectorRenderDeferred = false;
const bindingMutationGuard = createBindingMutationGuard();
const activeTitleFlushers = new Set();
const pendingTitleDrafts = new Map();
let hlMeasureCtx = null;
let lastFocusWasTab = false;

function flushAllTitleFields(opts = {}) {
  for (const entry of [...activeTitleFlushers]) {
    entry.flush(opts);
  }
}

function disposeTitleFields(targetKeys = null) {
  const keySet = targetKeys ? new Set(targetKeys) : null;
  for (const entry of [...activeTitleFlushers]) {
    if (!keySet || keySet.has(entry.key)) {
      entry.dispose();
      activeTitleFlushers.delete(entry);
    }
  }
  if (keySet) {
    for (const draftKey of [...pendingTitleDrafts.keys()]) {
      const idx = draftKey.indexOf('\x00');
      const rest = idx >= 0 ? draftKey.slice(idx + 1) : draftKey;
      const bKey = rest.split('|')[0];
      if (keySet.has(bKey)) pendingTitleDrafts.delete(draftKey);
    }
  }
}

function isAnyTitleComposing() {
  for (const entry of activeTitleFlushers) {
    if (entry.isComposing()) return true;
  }
  return false;
}

/** The field of an action that is being typed in: what it holds is saved when it is left. */
const typedField = () => {
  const el = document.activeElement;
  return el?.matches('#inspector .action-body :is(textarea, input[type="text"], input[type="number"])') ? el : null;
};
let leavingField = false;
/** Saves what is being typed: a field that is just taken away tells nobody. */
function leaveTypedField() {
  if (leavingField) return;
  leavingField = true;
  try {
    typedField()?.blur();
  } finally {
    leavingField = false;
  }
}

// Between the press and the release of a click nothing is drawn again, or the click would miss what it was for.
let pointerHeld = false;
let boardRenderDeferred = false;
const renderDeferred = () => {
  if (boardRenderDeferred) renderBoardWhenIdle();
  if (inspectorRenderDeferred) renderInspectorWhenIdle();
};
document.addEventListener('pointerdown', () => { pointerHeld = true; }, true);
for (const type of ['pointerup', 'pointercancel']) {
  document.addEventListener(type, () => { pointerHeld = false; setTimeout(renderDeferred); }, true);
}
window.addEventListener('blur', () => { pointerHeld = false; setTimeout(renderDeferred); });
// A native pop-up (select) swallows the pointerup of the press that opened it: the choice itself
// ends the press, so what the choice shows (the fields of a wait or an open) appears at once.
document.addEventListener('change', e => {
  if (e.target instanceof HTMLSelectElement) { pointerHeld = false; setTimeout(renderDeferred); }
}, true);
document.addEventListener('focusout', () => setTimeout(renderDeferred));

/** The device and the list. The click that ends the typing in a field is often on one of them. */
function renderBoardWhenIdle() {
  boardRenderDeferred = pointerHeld;
  if (pointerHeld) return;
  renderStage();
  renderList();
}

function renderInspectorWhenIdle() {
  if (isAnyTitleComposing() || typedField() || pointerHeld || leavingField) {
    inspectorRenderDeferred = true;
    return;
  }
  inspectorRenderDeferred = false;
  renderInspector();
}

function measureTitleTextPx(input, text) {
  if (!text) return 0;
  if (!hlMeasureCtx) {
    const c = document.createElement('canvas');
    hlMeasureCtx = c.getContext('2d');
  }
  if (!hlMeasureCtx) return text.length * 10;
  const cs = getComputedStyle(input);
  hlMeasureCtx.font = cs.font || `${cs.fontSize || '13px'} ${cs.fontFamily || 'sans-serif'}`;
  return hlMeasureCtx.measureText(text).width;
}

document.addEventListener('mousedown', e => {
  lastFocusWasTab = false;
  if (!activeTitleHl) return;
  if (activeTitleHl.field.contains(e.target) || activeTitleHl.picker.contains(e.target)) return;
  activeTitleHl.close();
});
/** Covers this window like the settings do while the window of the WIP picture or of the screen is open ('wip' or 'lcd'), the one opened last at the end. */
const coveredBy = new Set();
let focusBeforeCover = null;
function coverFor(what, open) {
  coveredBy.delete(what);
  if (open) coveredBy.add(what);
  const active = document.activeElement;
  if (open && active !== document.body) focusBeforeCover = active;
  $('#wip-cover').hidden = !coveredBy.size;
  if (open) { active?.blur(); return; }
  if (coveredBy.size) return;
  const back = focusBeforeCover;
  focusBeforeCover = null;
  // After the page behind the cover can be used again (see modal-focus.js).
  queueMicrotask(() => { if (back?.isConnected && document.activeElement === document.body) back.focus({ preventScroll: true }); });
}
$('#wip-cover').addEventListener('click', () => {
  const shown = [...coveredBy].at(-1) === 'lcd' ? tauri?.core.invoke('open_lcd') : tauri?.core.invoke('try_action', { action: { type: 'wip' }, delayMs: 0 });
  shown?.catch(e => toast(String(e)));
});
window.addEventListener('keydown', e => {
  if ($('#wip-cover').hidden) return;
  e.preventDefault();
  e.stopImmediatePropagation();
}, true);

document.addEventListener('keydown', e => {
  if (e.key === 'Tab') lastFocusWasTab = true;
  if (e.key === 'Escape' && !isImeKey(e) && activeTitleHl) {
    activeTitleHl.close();
  }
});
window.addEventListener('beforeunload', () => { flushAllTitleFields({ includeComposing: true }); });
document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'hidden') flushAllTitleFields({ includeComposing: false });
});

/**
 * Builds the dark highlight colour panel opened directly below a title selection
 * (up to 6 recent colours, + colour picker, × clear) in a single row.
 * Text colour is always automatic.
 */
function buildHighlightPanel({ color, hasTarget, onPointerDown, onPreview, onSelectRecent, onClear }) {
  const panel = document.createElement('div');
  panel.className = 'hl-panel';
  panel.hidden = true;

  const swatches = document.createElement('div');
  swatches.className = 'hl-panel-swatches';

  const recentHost = document.createElement('div');
  recentHost.className = 'hl-recent-host';

  const plusWrap = document.createElement('label');
  plusWrap.className = 'hl-plus-btn' + (!hasTarget && !color ? ' is-disabled' : '');
  plusWrap.title = tr('色を選択');
  plusWrap.setAttribute('aria-label', tr('色を選択'));
  plusWrap.addEventListener('mousedown', () => { onPointerDown?.(); });
  const plusGlyph = document.createElement('span');
  plusGlyph.textContent = '+';
  plusGlyph.setAttribute('aria-hidden', 'true');
  const colorInput = document.createElement('input');
  colorInput.type = 'color';
  colorInput.className = 'hl-color-native';
  colorInput.value = (isHexColor(color) ? color.trim().toUpperCase() : '#FF8800').toLowerCase();
  colorInput.disabled = !hasTarget && !color;
  const handleNativeColor = () => {
    const hex = colorInput.value.toUpperCase();
    onPreview(hex);
  };
  colorInput.addEventListener('input', handleNativeColor);
  colorInput.addEventListener('change', handleNativeColor);
  plusWrap.append(plusGlyph, colorInput);

  const clearBtn = document.createElement('button');
  clearBtn.type = 'button';
  clearBtn.className = 'icon-small hl-panel-clear';
  clearBtn.innerHTML = ICON_CLOSE;
  clearBtn.title = tr('強調をクリア');
  clearBtn.setAttribute('aria-label', tr('強調をクリア'));
  clearBtn.disabled = !color;
  clearBtn.addEventListener('mousedown', e => { e.preventDefault(); onPointerDown?.(); });
  clearBtn.addEventListener('click', () => { onClear(); });

  const refreshSwatches = activeBg => {
    const cur = isHexColor(activeBg) ? activeBg.trim().toUpperCase() : null;
    recentHost.replaceChildren();
    for (const c of getRecentHighlightColors()) {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'hl-recent-swatch' + (c === cur ? ' on' : '');
      b.style.background = c;
      b.title = c;
      b.setAttribute('aria-label', c);
      b.addEventListener('mousedown', e => { e.preventDefault(); onPointerDown?.(); });
      b.addEventListener('click', () => { onSelectRecent(c); });
      recentHost.append(b);
    }
    if (cur) colorInput.value = cur.toLowerCase();
  };
  refreshSwatches(color);

  swatches.append(recentHost, plusWrap, clearBtn);
  panel.append(swatches);
  return { panel, plusWrap, colorInput, clearBtn, refreshSwatches };
}

/** A small inline SVG of a Lucide icon. */
function iconSvg(name, size, markup = ICONS[name]) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  for (const [k, v] of Object.entries({ width: size, height: size, viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', 'stroke-width': 2, 'stroke-linecap': 'round', 'stroke-linejoin': 'round' })) svg.setAttribute(k, String(v));
  svg.innerHTML = markup;
  return svg;
}

/** Shown on the icon button while no icon is chosen; not one of the icons to pick. */
const NO_ICON_MARKUP = '<path d="M7 3 11 10H3Z"/><circle cx="17.5" cy="6.5" r="3.6"/><rect x="3.4" y="14" width="7" height="7" rx="1"/><path d="M17.5 13.6v7.8M13.6 17.5h7.8"/>';

/**
 * The icon button next to the title, and the popover it opens (app icon, custom image, or built-in grid).
 * `onSave` receives `{ icon, iconImage }` with at most one set (both `undefined` for none).
 */
function iconPicker(iconValue, imageId, onSave) {
  const currentImgUrl = resolveIconImage(imageId);
  const current = !currentImgUrl && iconValue && Object.hasOwn(ICONS, iconValue) ? iconValue : null;
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'icon-pick-btn';
  button.title = tr('アイコン');
  let btnImg = null;
  if (currentImgUrl) {
    btnImg = document.createElement('img');
    btnImg.className = 'icon-pick-img';
    btnImg.src = currentImgUrl;
    btnImg.alt = '';
    button.append(btnImg);
  } else if (current) {
    button.append(iconSvg(current, 20));
  } else {
    button.classList.add('is-empty');
    button.append(iconSvg(null, 20, NO_ICON_MARKUP));
  }

  const picker = document.createElement('div');
  picker.className = 'icon-picker';
  picker.hidden = true;

  const actions = document.createElement('div');
  actions.className = 'icon-picker-actions';

  const appBtn = document.createElement('button');
  appBtn.type = 'button';
  appBtn.className = 'btn-tonal small-btn';
  appBtn.textContent = tr('アプリケーション');

  const imgBtn = document.createElement('button');
  imgBtn.type = 'button';
  imgBtn.className = 'btn-tonal small-btn';
  imgBtn.textContent = tr('画像');
  imgBtn.addEventListener('click', async () => {
    imgBtn.disabled = true;
    try {
      const res = await backend.pickIconImageFile?.();
      if (res?.id && res?.dataUrl) {
        state.iconImages.set(res.id, res.dataUrl);
        onSave({ icon: undefined, iconImage: res.id });
      }
    } catch (e) {
      toast(String(e));
    } finally {
      imgBtn.disabled = false;
    }
  });

  const none = document.createElement('button');
  none.type = 'button';
  none.className = 'btn-outline small-btn icon-picker-none';
  none.textContent = tr('なし');
  none.title = tr('アイコンなし');
  none.addEventListener('click', () => onSave({ icon: undefined, iconImage: undefined }));

  actions.append(appBtn, imgBtn, none);
  picker.append(actions);

  const appPanel = document.createElement('div');
  appPanel.className = 'icon-picker-apps';
  appPanel.hidden = true;
  picker.append(appPanel);

  appBtn.addEventListener('click', async () => {
    if (!appPanel.hidden) {
      appPanel.hidden = true;
      return;
    }
    appPanel.hidden = false;
    appPanel.replaceChildren();
    const loading = document.createElement('div');
    loading.className = 'icon-picker-status';
    loading.textContent = tr('読み込み中…');
    appPanel.append(loading);

    let apps = [];
    try {
      apps = (await backend.runningApps?.()) ?? [];
    } catch {
      apps = [];
    }
    appPanel.replaceChildren();

    const pickFromApp = async target => {
      try {
        const res = await backend.saveAppIconImage?.(target);
        if (res?.id && res?.dataUrl) {
          state.iconImages.set(res.id, res.dataUrl);
          onSave({ icon: undefined, iconImage: res.id });
        }
      } catch (e) {
        toast(String(e));
      }
    };

    for (const a of apps) {
      const row = document.createElement('button');
      row.type = 'button';
      row.className = 'icon-picker-app-row';
      if (a.icon) {
        const ic = document.createElement('img');
        ic.className = 'app-icon';
        ic.src = a.icon;
        ic.alt = '';
        row.append(ic);
      }
      const name = document.createElement('span');
      name.textContent = a.name;
      row.append(name);
      row.addEventListener('click', () => pickFromApp(a.name));
      appPanel.append(row);
    }

    const fileBtn = document.createElement('button');
    fileBtn.type = 'button';
    fileBtn.className = 'icon-picker-app-row is-file';
    fileBtn.textContent = tr('ファイル…');
    fileBtn.addEventListener('click', async () => {
      fileBtn.disabled = true;
      try {
        const res = await backend.pickAppIconImage?.();
        if (res?.id && res?.dataUrl) {
          state.iconImages.set(res.id, res.dataUrl);
          onSave({ icon: undefined, iconImage: res.id });
        }
      } catch (e) {
        toast(String(e));
      } finally {
        fileBtn.disabled = false;
      }
    });
    appPanel.append(fileBtn);
  });

  const search = document.createElement('input');
  search.type = 'search';
  search.className = 'text-input menu-search icon-picker-search';
  search.placeholder = tr('アイコンを検索…');
  search.setAttribute('aria-label', tr('アイコンを検索'));
  const noMatch = document.createElement('p');
  noMatch.className = 'menu-empty';
  noMatch.textContent = tr('一致するアイコンがありません');
  noMatch.hidden = true;
  picker.append(search, noMatch);

  const groups = [];
  // Made when first opened: there are hundreds, and choosing a control draws two pickers.
  const drawIcons = () => ICON_GROUPS.forEach(g => {
    const h = document.createElement('div');
    h.className = 'icon-picker-group';
    h.textContent = tr(g.label);
    const grid = document.createElement('div');
    grid.className = 'icon-picker-grid';
    for (const it of g.items) {
      const b = document.createElement('button');
      b.type = 'button';
      b.title = tr(it.ja);
      b.dataset.icon = it.name;
      if (it.name === current) b.className = 'on';
      b.append(iconSvg(it.name, 18));
      b.addEventListener('click', () => onSave({ icon: it.name, iconImage: undefined }));
      grid.append(b);
    }
    picker.append(h, grid);
    groups.push({ h, grid });
  });
  const filterIcons = () => {
    const found = searchIcons(search.value);
    for (const { h, grid } of groups) {
      for (const b of grid.children) b.hidden = !!found && !found.has(b.dataset.icon);
      h.hidden = grid.hidden = !!found && ![...grid.children].some(b => !b.hidden);
    }
    noMatch.hidden = found?.size !== 0;
  };
  search.addEventListener('input', filterIcons);
  button.addEventListener('click', () => {
    picker.hidden = !picker.hidden;
    if (!picker.hidden && !groups.length) drawIcons();
    if (!picker.hidden) search.focus({ preventScroll: true });
  });
  return { button, picker };
}

/**
 * A "表示名" text field with inline backdrop highlight rendering, automatic range tracking
 * while editing, and a dark colour panel that opens directly below selected text or an
 * active highlight range.
 */
function titleField({
  pickerKey,
  value,
  highlight,
  highlightStart,
  highlightEnd,
  disabled = false,
  hasIcon = false,
  onSave,
  onEmpty,
}) {
  const field = document.createElement('div');
  field.className = 'field title-field';
  const lbl = document.createElement('span');
  lbl.className = 'field-label';
  lbl.textContent = tr('表示名');

  const wrap = document.createElement('div');
  wrap.className = 'title-input-wrap';
  const backdrop = document.createElement('div');
  backdrop.className = 'title-hl-backdrop';
  backdrop.setAttribute('aria-hidden', 'true');
  const input = document.createElement('input');
  input.type = 'text';
  input.maxLength = 20;
  input.value = value ?? '';
  input.disabled = disabled;

  // Its room is kept while there is nothing to empty, so that the text does not move.
  const empty = iconButton(ICON_CLOSE, tr('表示名とアイコンをクリア'), async () => {
    // What was just typed is saved first, in the field of an action too: left there, the cursor would take ⌘Z.
    leaveTypedField();
    flushPending({ includeComposing: true });
    closeAll();
    input.blur();
    await enqueueBindingSave.flushAll();
    await onEmpty();
  });
  empty.type = 'button';
  empty.classList.add('title-empty');
  // The field would save and may be drawn anew before the click arrives.
  empty.addEventListener('mousedown', e => e.preventDefault());
  const syncEmpty = () => { empty.disabled = disabled || !(input.value || hasIcon); };

  wrap.append(backdrop, input, empty);
  field.append(lbl, wrap);
  lbl.addEventListener('click', () => { if (!disabled) input.focus(); });

  let savedLabel = (value ?? '').trim();
  let curText = input.value;
  let hlBg = isHexColor(highlight) ? highlight.trim().toUpperCase() : null;
  let hlRange = resolveHighlightRange(curText, highlightStart, highlightEnd, hlBg);
  if (!hlRange) hlBg = null;
  let targetRange = hlRange;
  let panelInteracting = false;
  let pendingNativeColor = null;
  let dirty = false;
  let ignoreTabSelect = false;
  let isComposing = false;
  let disposed = false;

  const renderBackdrop = () => {
    syncEmpty();
    const validRange = hlBg ? resolveHighlightRange(input.value, hlRange?.start, hlRange?.end, hlBg) : null;
    backdrop.replaceChildren();
    if (!validRange) {
      wrap.classList.remove('has-hl');
      return;
    }
    const style = resolveHighlightStyle({ bg: hlBg, surfaceBg: '#FFFFFF' });
    if (!style) {
      wrap.classList.remove('has-hl');
      return;
    }
    wrap.classList.add('has-hl');
    const chars = Array.from(input.value);
    const pre = chars.slice(0, validRange.start).join('');
    const mid = chars.slice(validRange.start, validRange.end).join('');
    const post = chars.slice(validRange.end).join('');
    if (pre) backdrop.append(document.createTextNode(pre));
    const mark = document.createElement('mark');
    mark.className = 'title-hl-mark'
      + (validRange.start === 0 ? ' at-start' : '')
      + (validRange.end === chars.length ? ' at-end' : '');
    mark.style.background = style.bg;
    mark.style.color = style.text;
    if (style.border) mark.style.boxShadow = `inset 0 0 0 1px ${style.border}`;
    mark.textContent = mid;
    backdrop.append(mark);
    if (post) backdrop.append(document.createTextNode(post));
    backdrop.scrollLeft = input.scrollLeft;
  };

  const saveCurrent = (nextBg, nextRange, opts = { skipInspector: true }) => {
    if (disposed || !input.isConnected) return;
    const rawVal = input.value;
    const trimmed = rawVal.trim();
    savedLabel = trimmed;
    dirty = false;
    if (!trimmed) {
      onSave({
        label: undefined,
        highlight: undefined,
        highlightStart: undefined,
        highlightEnd: undefined,
      }, opts);
      return;
    }
    let finalRange = nextBg && nextRange ? nextRange : null;
    if (finalRange && trimmed !== rawVal) {
      finalRange = remapHighlightRangeForTrim(rawVal, finalRange);
    }
    finalRange = nextBg && finalRange
      ? resolveHighlightRange(trimmed, finalRange.start, finalRange.end, nextBg)
      : null;
    if (!finalRange) {
      if (nextBg) {
        hlBg = null;
        hlRange = null;
        pendingNativeColor = null;
        renderBackdrop();
        refreshSwatches(null);
        syncPanelControls();
      }
      onSave({
        label: trimmed,
        highlight: undefined,
        highlightStart: undefined,
        highlightEnd: undefined,
      }, opts);
      return;
    }
    onSave({
      label: trimmed,
      highlight: nextBg,
      highlightStart: finalRange.start,
      highlightEnd: finalRange.end,
    }, opts);
  };

  const flushPending = ({ includeComposing = false } = {}) => {
    if (disposed || !input.isConnected) return false;
    if (isComposing && !includeComposing) return false;
    const hadPendingColor = pendingNativeColor;
    pendingNativeColor = null;
    if (hadPendingColor) {
      pushRecentHighlightColor(hadPendingColor);
      refreshSwatches(hlBg);
    }
    if (dirty || input.value.trim() !== savedLabel) {
      saveCurrent(hlBg ?? undefined, hlRange, { skipInspector: true });
      return true;
    }
    return false;
  };
  activeTitleFlushers.add({
    key: String(pickerKey || '').split('|')[0],
    flush: flushPending,
    isComposing: () => isComposing,
    dispose: () => { disposed = true; dirty = false; },
  });

  const { panel, plusWrap, colorInput, clearBtn, refreshSwatches } = buildHighlightPanel({
    color: hlBg,
    hasTarget: Boolean(targetRange),
    onPointerDown: () => {
      panelInteracting = true;
      wrap.classList.add('is-editing');
    },
    onPreview: hex => {
      const range = targetRange ?? hlRange;
      if (!range || !hex) return;
      hlBg = hex;
      hlRange = range;
      pendingNativeColor = hex;
      dirty = true;
      renderBackdrop();
      syncPanelControls();
      // Keep the native <input type="color"> intact in the DOM: do not rebuild swatches or inspector.
      for (const b of panel.querySelectorAll('.hl-recent-swatch')) {
        b.classList.toggle('on', b.title === hex);
      }
    },
    onSelectRecent: hex => {
      const range = targetRange ?? hlRange;
      if (!range || !hex) return;
      if (pendingNativeColor && pendingNativeColor !== hex) {
        pushRecentHighlightColor(pendingNativeColor);
      }
      pendingNativeColor = null;
      dirty = false;
      panelInteracting = false;
      hlBg = hex;
      hlRange = range;
      pushRecentHighlightColor(hex);
      renderBackdrop();
      refreshSwatches(hex);
      syncPanelControls();
      panel.hidden = true;
      if (activeTitleHl?.field === field) activeTitleHl = null;
      saveCurrent(hex, range, { skipInspector: true });
      if (document.activeElement === input) input.blur();
      wrap.classList.remove('is-editing');
    },
    onClear: () => {
      // A name typed just now stays when the color is taken back.
      if (input.value.trim() !== (savedLabel ?? '')) saveCurrent(hlBg ?? undefined, hlRange, { skipInspector: true });
      pendingNativeColor = null;
      hlBg = null;
      hlRange = null;
      dirty = false;
      panelInteracting = false;
      renderBackdrop();
      refreshSwatches(null);
      syncPanelControls();
      panel.hidden = true;
      if (activeTitleHl?.field === field) activeTitleHl = null;
      saveCurrent(undefined, null, { skipInspector: true, canUndo: true });
      if (document.activeElement === input) input.blur();
      wrap.classList.remove('is-editing');
    },
  });
  wrap.append(panel);

  const syncPanelControls = () => {
    const canPick = Boolean(targetRange || hlBg);
    colorInput.disabled = !canPick;
    plusWrap.classList.toggle('is-disabled', !canPick);
    clearBtn.disabled = !hlBg;
  };

  const positionPanelForRange = range => {
    if (!range) return;
    const chars = Array.from(input.value);
    const before = chars.slice(0, range.start).join('');
    const padLeft = 8;
    const desiredLeft = padLeft + measureTitleTextPx(input, before) - input.scrollLeft;
    const wrapRect = wrap.getBoundingClientRect();
    const inspRect = wrap.closest('.insp')?.getBoundingClientRect();
    const panelW = panel.offsetWidth || 236;
    if (inspRect && wrapRect.width > 0) {
      const minLeft = Math.round(inspRect.left + 4 - wrapRect.left);
      const maxLeft = Math.round(inspRect.right - 4 - wrapRect.left - panelW);
      panel.style.left = `${Math.max(minLeft, Math.min(maxLeft, Math.round(desiredLeft)))}px`;
    } else {
      panel.style.left = `${Math.max(0, Math.round(desiredLeft))}px`;
    }
  };

  const closeAll = () => {
    panelInteracting = false;
    panel.hidden = true;
    if (activeTitleHl?.field === field) activeTitleHl = null;
    if (document.activeElement !== input) wrap.classList.remove('is-editing');
    flushPending();
  };

  const showPanel = range => {
    if (disabled || !range) return;
    if (activeTitleHl && activeTitleHl.field !== field) activeTitleHl.close();
    if (pendingNativeColor && hlRange && (hlRange.start !== range.start || hlRange.end !== range.end)) {
      flushPending();
    }
    targetRange = range;
    refreshSwatches(hlBg);
    syncPanelControls();
    panel.hidden = false;
    positionPanelForRange(range);
    activeTitleHl = { field, picker: panel, close: closeAll, flush: flushPending };
  };

  const syncPanelFromSelection = () => {
    if (disabled || document.activeElement !== input) return;
    const val = input.value;
    if (!val) {
      targetRange = null;
      syncPanelControls();
      if (!panelInteracting) closeAll();
      return;
    }
    const s = utf16ToCodePointOffset(val, input.selectionStart);
    const e = utf16ToCodePointOffset(val, input.selectionEnd);
    if (s < e) {
      showPanel({ start: s, end: e });
      return;
    }
    if (hlRange && s >= hlRange.start && s <= hlRange.end) {
      showPanel(hlRange);
      return;
    }
    targetRange = null;
    syncPanelControls();
    if (!panelInteracting) closeAll();
  };

  input.addEventListener('compositionstart', () => {
    isComposing = true;
    wrap.classList.add('is-composing');
  });
  input.addEventListener('compositionend', () => {
    isComposing = false;
    wrap.classList.remove('is-composing');
    const nextVal = input.value;
    if (hlRange) {
      const nextRange = adjustHighlightRange(curText, nextVal, hlRange);
      if (nextRange) {
        hlRange = nextRange;
      } else {
        hlRange = null;
        hlBg = null;
        pendingNativeColor = null;
      }
    }
    curText = nextVal;
    dirty = true;
    renderBackdrop();
  });

  input.addEventListener('input', () => {
    if (isComposing) return;
    const nextVal = input.value;
    if (hlRange) {
      const nextRange = adjustHighlightRange(curText, nextVal, hlRange);
      if (nextRange) {
        hlRange = nextRange;
      } else {
        hlRange = null;
        hlBg = null;
        pendingNativeColor = null;
      }
    }
    curText = nextVal;
    dirty = true;
    renderBackdrop();
    if (!panelInteracting) {
      panel.hidden = true;
      if (activeTitleHl?.field === field) activeTitleHl = null;
    }
  });

  input.addEventListener('scroll', () => {
    backdrop.scrollLeft = input.scrollLeft;
    if (!panel.hidden && targetRange) positionPanelForRange(targetRange);
  });

  input.addEventListener('select', () => {
    if (ignoreTabSelect) {
      ignoreTabSelect = false;
      return;
    }
    syncPanelFromSelection();
  });
  input.addEventListener('click', syncPanelFromSelection);
  input.addEventListener('keyup', e => {
    if (e.key === 'Escape' && !isImeKey(e)) {
      closeAll();
      return;
    }
    if (e.key.startsWith('Arrow') || e.key === 'Home' || e.key === 'End' || e.shiftKey || ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'a')) {
      syncPanelFromSelection();
    }
  });

  input.addEventListener('focus', () => {
    panelInteracting = false;
    wrap.classList.add('is-editing');
    if (lastFocusWasTab) {
      ignoreTabSelect = true;
      lastFocusWasTab = false;
    }
  });
  input.addEventListener('blur', () => {
    ignoreTabSelect = false;
    if (panelInteracting) return;
    wrap.classList.remove('is-editing');
    const saved = flushPending();
    if (!saved && inspectorRenderDeferred) renderInspectorWhenIdle();
  });
  input.addEventListener('change', () => {
    if (panelInteracting) return;
    flushPending();
  });
  input.addEventListener('keydown', e => {
    if (e.key === 'Enter' && !isImeKey(e)) input.blur();
    if (e.key === 'Escape' && !isImeKey(e)) closeAll();
  });
  input.addEventListener('mouseup', () => {
    ignoreTabSelect = false;
    syncPanelFromSelection();
  });

  renderBackdrop();
  syncPanelControls();
  return { field, closePicker: closeAll };
}

/**
 * One action slot: type chips (with a clear button once a type is chosen) and the editor of that type.
 * `onChange(action or update, draft key, canUndo, settled, left)`: `left` is what is kept beside the action, as `unfinished` gives it for it when left out.
 */
function actionEditor({ key, which, action, savedAction, draft, savedDraft, allowHold, disabled, onChange }) {
  const wrap = document.createElement('div');
  wrap.className = 'action' + (disabled ? ' is-disabled' : '');
  if (disabled) {
    const p = document.createElement('p');
    p.className = 'hint-small';
    p.textContent = disabled;
    wrap.append(p);
    return wrap;
  }
  const curProf = profile();
  const isCommon = !curProf || curProf.id === 'common';
  const draftKey = `${key}|${which}`;
  const queueKey = `${state.profile}\0${key}`;
  const slot = `${queueKey}|${which}`;
  // What was left unfinished is there again after another profile was shown, or Patty was closed. Until it is edited it
  // goes with what is saved: an edit on its way can leave it behind.
  const held = state.drafts.get(draftKey);
  if (!held || draftsAsSaved.has(held)) {
    state.drafts.delete(draftKey);
    if (draft) {
      draftsAsSaved.add(draft);
      state.drafts.set(draftKey, draft);
    }
  }
  const inHand = state.drafts.get(draftKey);
  const shown = macrosOnTheWay.shown(slot, inHand, action, draftsAsSaved.has(inHand));
  let isRemoving = false;
  /** Saves `a` in place of what is there: a macro, or null for none. `next` is what it becomes on screen, `over` the draft it was made from. */
  const saveMacro = (a, next, over, draft = null, left = undefined) => {
    const settled = macrosOnTheWay.set(slot, next, over);
    return onChange(a, draft, isRemoving, settled, left)?.finally(settled);
  };
  wrap.append(typeChips(
    shown?.type ?? null,
    type => {
      if (type === 'music' && isKnobKey(key)) { onChange(knobVolume(key), draftKey); return; }
      const blank = type === 'music' ? blankMusic({ isMacos: state.isMacos, musicService }) : blankAction(type);
      if (type === 'memo' || type === 'wip' || type === 'mouse') { onChange(blank, draftKey); return; } // works as it is
      undo.clear(); // a new action is being set: taking the old one back would drop it
      state.drafts.set(draftKey, blank);
      renderInspector();
    },
    async () => {
      stopRecording();
      // Text typed just now is saved by the click that brought us here, after this was drawn.
      await enqueueBindingSave.flushAll();
      const saved = savedAction() ?? savedDraft();
      // Only what is saved asks; an unsaved draft is just dropped.
      if (saved && !await confirmClear(
        tr('アクションをクリア'),
        which === 'longPress' ? tr('長押しのアクションをクリアしますか？') : tr('このアクションをクリアしますか？'),
      )) return;
      // Gone once that is saved, or it would come back from what is there until then.
      const shownDraft = state.drafts.get(draftKey);
      if (!saved) { state.drafts.delete(draftKey); renderInspector(); return; }
      await takeOut(queueKey, () => {
        isRemoving = true; // also when only something unfinished goes
        try {
          return saved.type === 'sequence' ? saveMacro(null, null, shownDraft, draftKey) : onChange(null, draftKey, isRemoving);
        } finally {
          isRemoving = false;
        }
      });
    },
    { allowMenu: state.isMacos && !isCommon, allowMusic: true, allowFloat: true, knob: isKnobKey(key) },
  ));
  if (!shown?.type) return wrap;
  wrap.append(actionBody(shown, {
    allowHold,
    isKnob: isKnobKey(key),
    isLong: which === 'longPress',
    slot: draftKey,
    toast,
    backend,
    isMacos: state.isMacos,
    isCommonProfile: isCommon,
    profileApp: isCommon ? null : (curProf.app || curProf.name),
    profileAppLabel: isCommon ? null : curProf.name,
    sound: {
      volume: () => soundVolume,
      setVolume: v => setVolume(v)?.catch(soundFailed),
      hears: () => prefs.get('soundPreview', true) !== false,
      setHears: on => { prefs.set('soundPreview', on); if (!on) sounds.endPreview(); },
      preview: id => sounds.preview(id).catch(soundFailed),
    },
    musicService,
    recording: { get: () => state.recording, set: c => { state.recording = c; } },
    onChange: a => (a?.type === 'sequence' ? saveMacro(a, a, state.drafts.get(draftKey), draftKey) : onChange(a, draftKey, isRemoving)),
    removing: fn => {
      isRemoving = true;
      try { fn(); } finally { isRemoving = false; }
    },
    onDraft: (a, emptied = false) => {
      state.drafts.set(draftKey, a);
      // Asked now: a save can have ended since this was drawn, while a pointer was held.
      const current = () => macrosOnTheWay.current(slot, savedAction());
      // What is on its way to the file, or could not be written and is tried again, may differ from what is saved now.
      const unsettled = enqueueBindingSave.hasPending() || unsavedEdits.has(queueKey);
      const left = unfinished(a) ?? null; // null: nothing is kept beside it
      const isNew = now => unsettled || !sameAction(now, savedAction()) || !sameAction(left, savedDraft());
      if (a.type === 'sequence') {
        // One step still being filled in must not keep the others from being saved, nor one taken out go on running.
        const running = runningMacro(a);
        if (isNew(running)) saveMacro(running, left ?? running, null, null, left);
      // What it did was taken away, or another kind was chosen: the saved one must not go on running unseen.
      } else if (emptied && (sameGroup(current(), a) || isNew(null))) {
        onChange(Object.assign(latest => (sameGroup(latest, a) ? null : latest), { whole: true }), null, false, undefined, left);
      }
      renderInspectorWhenIdle();
    },
  }));
  return wrap;
}

function stopRecording() {
  state.recording?.abort();
  state.recording = null;
  cancelCountdown();
}

// Recording takes every key first: what is typed into a field would become the shortcut.
document.addEventListener('focusin', e => { if (state.recording && typesText(e.target)) stopRecording(); });

const enqueueBindingSave = createBindingSaveQueue();
const unsavedEdits = createUnsavedEdits();
const macrosOnTheWay = createMacrosOnTheWay();
/** The drafts in `state.drafts` that were put there from the settings, and not made here. */
const draftsAsSaved = new WeakSet();

function save(key, bindingOrFn, targetProfile = state.profile, clearDraftKey = null, options = {}) {
  const queueKey = `${targetProfile}\0${key}`;
  const draft = state.drafts.get(clearDraftKey);
  const madeAt = unsavedEdits.mark();
  const write = async (again = false) => {
    const binding = typeof bindingOrFn === 'function' ? bindingOrFn() : bindingOrFn;
    const clean = Object.fromEntries(Object.entries(binding).filter(([, v]) => v !== undefined && v !== ''));
    // One that failed before must not hold up everything for good: a long press that was set since does not go with it.
    if (again && clean.press?.hold && (clean.longPress || clean.longPressDraft)) return;
    const empty = isBindingEmpty(clean);
    const before = ownBindingsAt(targetProfile, [key]);
    const after = { [key]: empty ? null : clean };
    const next = await backend.setBinding(key, after[key], targetProfile);
    // The × of an action, of a part of it, of the long press or of a title can be taken back; any other edit ends what could be.
    const longGone = options?.part === 'long' && !!before[key] && hasLongPress(before[key]);
    const changed = JSON.stringify(before[key]) !== JSON.stringify(after[key]);
    if (dropsAction(before[key], after[key]) || longGone || (changed && options?.canUndo && before[key])) recordBindingUndo(targetProfile, before, after);
    else if (changed) undo.clear();
    state.config = next;
    options?.settled?.();
    // A draft made while this was being saved is newer than what was saved.
    draftSaved(draft);
    const inHand = state.drafts.get(clearDraftKey);
    if (clearDraftKey && (inHand === draft || draftsAsSaved.has(inHand))) state.drafts.delete(clearDraftKey);
    renderBoardWhenIdle();
    if (!options?.skipInspector || inspectorRenderDeferred) renderInspectorWhenIdle();
  };
  return enqueueBindingSave(queueKey, async () => {
    try {
      await write();
      unsavedEdits.saved(queueKey, madeAt, options);
    } catch (e) {
      options?.settled?.();
      unsavedEdits.failed(queueKey, madeAt, async () => {
        if (!profiles().some(p => p.id === targetProfile)) return; // removed since
        await write(true);
      }, options);
      toast(String(e));
      renderInspectorWhenIdle();
    }
  });
}

// ---------- app-specific profiles (Keyboard Maestro style: running apps list + choose from Applications) ----------

function makeProfileId(appName) {
  const slug = appName.trim().toLowerCase().replace(/[^a-z0-9\u3040-\u30ff\u3400-\u9fff]+/g, '-').replace(/^-+|-+$/g, '') || 'app';
  let id = `app:${slug}`;
  let n = 2;
  while (profiles().some(p => p.id === id)) {
    id = `app:${slug}-${n++}`;
  }
  return id;
}

async function addOrSwitchAppProfile(appName, displayLabel = null) {
  const cleanName = (appName ?? '').trim();
  if (!cleanName) return;
  const existing = findProfileForApp(profiles(), cleanName);
  if (existing) {
    switchProfile(existing.id);
    return;
  }
  const cleanLabel = (displayLabel ?? '').trim() || cleanName;
  const sourceId = await askProfileSource(cleanLabel, state.appIcons.get(cleanName) ?? null);
  if (sourceId === null) return;
  leaveTypedField();
  try {
    let target;
    let created = false;
    if (!await commitConfig(b => {
      target = findProfileForApp(profiles(), cleanName);
      if (target) return state.config;
      const source = profiles().find(p => p.id === sourceId);
      if (sourceId && !source) throw new Error(tr('複製元が見つかりません'));
      target = {
        id: makeProfileId(cleanName),
        name: cleanLabel.slice(0, 40),
        app: cleanName,
        bindings: copyProfileBindings(source, cleanName),
        ...presetFields(source),
      };
      created = true;
      return b.setProfiles([...profiles(), target]);
    })) return;
    if (created) log(tr`プロファイル「${target.name}」を追加しました`, 'info');
    switchProfile(target.id);
  } catch (e) {
    toast(String(e));
  }
}

let profileSourceResolve = null;

function closeProfileSourceModal(sourceId = null) {
  $('#profile-source-modal').hidden = true;
  const resolve = profileSourceResolve;
  profileSourceResolve = null;
  resolve?.(sourceId);
}

function askProfileSource(appLabel, icon = null) {
  if (profileSourceResolve) closeProfileSourceModal();
  const modal = $('#profile-source-modal');
  const form = $('#profile-source-form');
  const blank = form.elements.source[0];
  const list = $('#profile-source-existing');
  const choices = copySources(profilesForDisplay());
  // Nothing to copy from: there is nothing to ask.
  if (!choices.length) return Promise.resolve('');
  list.replaceChildren(...choices.map((p, n) => {
    const row = document.createElement('label'), radio = document.createElement('input'), face = document.createElement('span'), name = document.createElement('span');
    radio.className = 'chip-radio';
    radio.type = 'radio';
    radio.name = 'from';
    radio.value = p.id;
    radio.checked = n === 0;
    face.className = 'source-row';
    const icon = iconForProfile(p);
    if (icon) {
      const img = document.createElement('img');
      img.src = icon;
      img.alt = '';
      face.append(img);
    }
    name.textContent = profileLabel(p);
    face.append(name);
    row.append(radio, face);
    return row;
  }));
  // More than fit: room between the rows and the bar.
  list.classList.toggle('scrolls', choices.length > 5);
  blank.checked = true;
  const chosen = () => list.querySelector('input:checked')?.value ?? '';
  const updateList = () => { list.hidden = form.elements.source.value !== 'existing'; };
  updateList();
  form.onchange = updateList;
  form.onsubmit = event => {
    event.preventDefault();
    const existing = form.elements.source.value === 'existing';
    if (existing && !chosen()) return;
    closeProfileSourceModal(existing ? chosen() : '');
  };
  $('#profile-source-app').textContent = appLabel;
  const appIcon = $('#profile-source-icon');
  appIcon.hidden = !icon;
  if (icon) appIcon.src = icon;
  else appIcon.removeAttribute('src');
  $('#profile-btn').focus();
  modal.hidden = false;
  blank.focus();
  return new Promise(resolve => { profileSourceResolve = resolve; });
}

function switchProfile(profileId) {
  stopRecording();
  leaveTypedField(); // it belongs to the profile that is left
  state.profile = profileId;
  state.drafts.clear();
  refresh();
}

let confirmResolve = null;

/** Runs `close` for a click outside the box. A drag that began inside, such as selecting text, also ends as a click there. */
function onBackdropClick(id, close) {
  const backdrop = $(`#${id}`);
  let outside = false;
  backdrop?.addEventListener('pointerdown', e => { outside = e.target === backdrop; });
  backdrop?.addEventListener('click', e => { if (outside && e.target === backdrop) close(); });
}

function closeConfirmModal(accepted) {
  const modal = $('#confirm-modal');
  if (modal) modal.hidden = true;
  const resolve = confirmResolve;
  confirmResolve = null;
  resolve?.(accepted);
}

/**
 * `message` is a string, or { button, text } to start with a button ({ name, icon, iconImage }), in a frame.
 * `skippable` shows a "don't ask again" box; read its state from `#confirm-skip` after the promise resolves.
 * `extra` ({ label, run }) adds a button that keeps the question open; `run` returns the new message,
 * or null when nothing was done.
 * `okOnly` leaves out the cancel button: there is nothing to choose.
 * `okIsMain` makes the OK button the main one, at the right end; otherwise that is the cancel button.
 */
function askConfirm(title, message, okLabel = tr('削除する'), { skippable = false, okIsMain = false, cancelLabel = tr('キャンセル'), unprompted = false, okOnly = false } = {}) {
  stopRecording();
  const modal = $('#confirm-modal');
  if (!modal) return Promise.resolve(true);
  if (confirmResolve) closeConfirmModal(false);
  const skipRow = $('#confirm-skip-row');
  if (skipRow) skipRow.hidden = !skippable;
  const skip = $('#confirm-skip');
  if (skip) skip.checked = false;
  $('#confirm-title').textContent = title;
  if (typeof message === 'string') {
    $('#confirm-message').textContent = message;
  } else {
    showButtonSentence($('#confirm-message'), message);
  }
  const okBtn = $('#confirm-ok');
  okBtn.textContent = okLabel;
  const cancelBtn = $('#confirm-cancel');
  cancelBtn.textContent = cancelLabel;
  cancelBtn.hidden = okOnly;
  okBtn.className = okIsMain || okOnly ? 'btn-filled' : 'btn-tonal btn-danger';
  cancelBtn.className = okIsMain ? 'btn-tonal' : 'btn-filled';
  okBtn.parentElement.append(...(okIsMain ? [cancelBtn, okBtn] : [okBtn, cancelBtn]));
  modal.hidden = false;
  // Opened by Patty itself, not by a click: the focus ring would show as if the keyboard were in
  // use. Hidden until a key is pressed.
  const first = okOnly ? okBtn : cancelBtn;
  for (const b of [okBtn, cancelBtn]) b.classList.toggle('no-ring', unprompted && b === first);
  if (unprompted) modal.addEventListener('keydown', () => first.classList.remove('no-ring'), { once: true });
  first.focus();
  return new Promise(resolve => {
    confirmResolve = resolve;
  });
}

/** Asks before Patty restarts. A WIP picture that was not written to a file ends with it: when a button of a device brought
 * one while this was open, it asks again. */
async function askRestart(title, message, okLabel) {
  for (let loses = await backend.wipPictureKept(); ; loses = true) {
    const ok = await askConfirm(
      title,
      loses ? tr`${message}。WIP画像の、書き出していない画像は失われます` : message,
      okLabel,
      { okIsMain: true },
    );
    if (!ok || loses || !await backend.wipPictureKept()) return ok;
  }
}

async function deleteCurrentProfile() {
  if (isCommonProfile()) return;
  const cur = profile();
  if (!cur) return;
  const ok = await askConfirm(
    tr('プロファイルを削除'),
    tr`プロファイル「${cur.name}」を削除しますか？このアプリケーション専用のアクションは元に戻せません`,
  );
  if (!ok) return;
  try {
    if (!await commitConfig(b => b.setProfiles(profiles().filter(p => p.id !== cur.id)))) return;
    unsavedEdits.forget(key => key.startsWith(`${cur.id}\0`));
    state.profile = 'common';
    state.drafts.clear();
    log(tr`プロファイル「${cur.name}」を削除しました`, 'info');
    refresh();
  } catch (e) {
    toast(String(e));
  }
}

async function openAddAppProfileMenu(anchor) {
  let running = [];
  try {
    running = (await backend.runningApps?.()) ?? [];
  } catch {
    running = [];
  }
  for (const app of running) {
    if (app.icon) state.appIcons.set(app.name, app.icon);
  }
  const items = [];
  if (running.length) {
    for (const app of running) {
      const already = !!findProfileForApp(profiles(), app.name);
      const displayName = app.label || app.name;
      items.push({
        label: already ? tr`${displayName} (追加済み)` : displayName,
        icon: app.icon ?? state.appIcons.get(app.name) ?? null,
        checked: already,
        action: () => addOrSwitchAppProfile(app.name, app.label),
      });
    }
  } else {
    items.push({ label: tr('(取得できませんでした)'), disabled: true });
  }
  items.push({ divider: true });
  items.push({
    label: tr('ほかのアプリケーションを選択…'),
    action: async () => {
      try {
        const pickedName = await backend.pickApp?.();
        if (pickedName) await addOrSwitchAppProfile(pickedName);
      } catch (e) {
        toast(String(e));
      }
    },
  });
  // Force open the menu with the running apps list under the profile button.
  $('#menu').hidden = true;
  openMenu(anchor, items, { wide: true });
}

async function openProfileMenu(anchor) {
  await ensureProfileIcons();
  const curProf = profile();
  const items = [
    ...profilesForDisplay().map(p => ({
      label: profileLabel(p),
      icon: iconForProfile(p),
      checked: p.id === state.profile,
      action: () => { if (p.id !== state.profile) switchProfile(p.id); }, // it would drop what is half made
    })),
    {
      label: tr('+ アプリケーション別のプロファイルを追加…'),
      action: () => openAddAppProfileMenu(anchor),
    },
  ];
  items.push(
    { divider: true },
    {
      label: tr('チートシートを出力…'),
      disabled: instances().length === 0,
      action: () => showPrintModal(true),
    },
  );
  if (!isCommonProfile() && curProf) {
    items.push({
      label: tr('プロファイルの管理'),
      children: [{
        quoted: curProf.name,
        label: tr`「${NAME_HERE}」を削除`,
        danger: true,
        action: () => deleteCurrentProfile(),
      }],
    });
  }
  openMenu(anchor, items, { wide: true });
}

const pickedToPrint = () => pickedDevices(instances().map(i => i.id), state.printDevices, storedIds('padkey.cheatsheet.excluded.v1') ?? []);

function deviceCheck({ device, layout }) {
  const label = document.createElement('label');
  label.className = 'print-device-check';
  const box = document.createElement('input');
  box.type = 'checkbox';
  box.checked = pickedToPrint().includes(device.id);
  box.addEventListener('change', () => {
    const others = pickedToPrint().filter(id => id !== device.id);
    state.printDevices = box.checked ? [...others, device.id] : others;
    try {
      localStorage.setItem('padkey.cheatsheet.devices.v1', JSON.stringify(state.printDevices));
    } catch (e) {
      console.error('出力するデバイスを保存できませんでした', e);
    }
    renderPrintModal();
  });
  label.append(box, document.createTextNode(device.name || layout.name));
  return label;
}

/** The devices ticked in the print panel; print, preview and image export use only these. */
function cheatsheetEntries() {
  const picked = pickedToPrint();
  return allCheatsheetEntries().filter(e => picked.includes(e.device.id));
}

function allSealEntries() {
  return allCheatsheetEntries().filter(e => supportsSeals(e.layout.id));
}

function sealEntries() {
  const picked = pickedToPrint();
  return allSealEntries().filter(e => picked.includes(e.device.id));
}

/** As it is now: the profile can be changed while the pictures are made. */
function allCheatsheetEntries() {
  const shownProfile = profile();
  return instances()
    .map(device => {
      const layout = state.layouts[device.layout];
      if (!layout) return null;
      const owner = ownerOf(device);
      return {
        device,
        layout,
        title: profileLabel(shownProfile),
        masterSets: masterLines(state.config),
        assigned: key => {
          const binding = shownProfile?.bindings[`${owner}/${key}`] ?? null;
          return printDisplayEntry(binding, actionText, resolveIconImage, { textOnly: isKnobKey(key) });
        },
      };
    })
    .filter(Boolean);
}

function renderSealModal() {
  const chipsEl = $('#print-paper-chips');
  const metaEl = $('#print-paper-meta');
  const previewEl = $('#print-preview');
  const okBtn = $('#print-ok');
  const sealPngBtn = $('#seal-export-png');
  const colorChipsEl = $('#seal-color-chips');
  const shapeChipsEl = $('#seal-shape-chips');
  if (!chipsEl || !previewEl) return;

  const paperLabel = $('#print-paper-label');
  if (paperLabel) paperLabel.textContent = tr('用紙サイズ');

  const devicesEl = $('#print-devices');
  if (devicesEl) {
    devicesEl.replaceChildren(...allSealEntries().map(deviceCheck));
  }

  const dims = sealPaperDimensions(state.sealPaper);
  chipsEl.replaceChildren(...SEAL_PAPER_SIZES.map(p => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'sound-kind' + (p.id === state.sealPaper ? ' on' : '');
    b.setAttribute('role', 'radio');
    b.setAttribute('aria-checked', String(p.id === state.sealPaper));
    b.textContent = p.label;
    b.addEventListener('click', () => {
      state.sealPaper = p.id;
      renderPrintModal();
    });
    return b;
  }));

  if (colorChipsEl) {
    const colorOptions = [
      { id: 'color', label: tr('カラー') },
      { id: 'mono', label: tr('白黒') },
    ];
    colorChipsEl.replaceChildren(...colorOptions.map(opt => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'sound-kind' + (opt.id === state.sealColor ? ' on' : '');
      b.setAttribute('role', 'radio');
      b.setAttribute('aria-checked', String(opt.id === state.sealColor));
      b.textContent = opt.label;
      b.addEventListener('click', () => {
        state.sealColor = opt.id;
        renderPrintModal();
      });
      return b;
    }));
  }

  if (shapeChipsEl) {
    shapeChipsEl.replaceChildren(...SEAL_SHAPES.map(opt => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'sound-kind' + (opt.id === state.sealShape ? ' on' : '');
      b.setAttribute('role', 'radio');
      b.setAttribute('aria-checked', String(opt.id === state.sealShape));
      b.textContent = opt.label;
      b.addEventListener('click', () => {
        state.sealShape = opt.id;
        prefs.set('sealShape', state.sealShape);
        renderPrintModal();
      });
      return b;
    }));
  }

  const entries = sealEntries();
  const pages = layoutSealPages(entries, state.sealPaper, { shape: state.sealShape });

  if (metaEl) {
    const pagesText = pages.length > 0 ? tr` / ${pages.length}ページ` : '';
    metaEl.textContent = tr`${dims.widthMm}×${dims.heightMm}mm (縦)${pagesText}`;
  }

  if (pages.length === 0) {
    const empty = document.createElement('div');
    empty.className = 'print-empty';
    empty.textContent = tr('アクションがありません');
    previewEl.replaceChildren(empty);
  } else {
    const blocks = pages.map((page, idx) => {
      const block = document.createElement('div');
      block.className = 'print-page-block';
      const section = document.createElement('section');
      section.className = 'seal-page';
      section.style.aspectRatio = `${page.widthMm} / ${page.heightMm}`;
      section.append(buildSealPageSvg({
        page,
        colorMode: state.sealColor,
        printSizing: false,
        idPrefix: `seal-preview-${idx}-`,
      }));
      block.append(section);
      return block;
    });
    previewEl.replaceChildren(...blocks);
  }

  const disabled = pages.length === 0;
  if (okBtn) okBtn.disabled = disabled;
  if (sealPngBtn) sealPngBtn.disabled = disabled;
}

function renderPrintModal() {
  const isSeal = state.printMode === 'seal';
  const csModeBtn = $('#print-mode-cheatsheet');
  const sealModeBtn = $('#print-mode-seal');
  if (csModeBtn) {
    csModeBtn.classList.toggle('on', !isSeal);
    csModeBtn.setAttribute('aria-checked', String(!isSeal));
  }
  if (sealModeBtn) {
    sealModeBtn.classList.toggle('on', isSeal);
    sealModeBtn.setAttribute('aria-checked', String(isSeal));
  }

  const sealColorGroup = $('#seal-color-group');
  const sealShapeGroup = $('#seal-shape-group');
  const csExportBtn = $('#print-export-png');
  const sealExportBtn = $('#seal-export-png');
  if (sealColorGroup) sealColorGroup.hidden = !isSeal;
  if (sealShapeGroup) sealShapeGroup.hidden = !isSeal;
  if (csExportBtn) csExportBtn.hidden = isSeal;
  if (sealExportBtn) sealExportBtn.hidden = !isSeal;

  if (isSeal) {
    renderSealModal();
    return;
  }

  const paperLabel = $('#print-paper-label');
  if (paperLabel) paperLabel.textContent = tr('用紙サイズ');

  const chipsEl = $('#print-paper-chips');
  const metaEl = $('#print-paper-meta');
  const previewEl = $('#print-preview');
  const okBtn = $('#print-ok');
  const exportBtn = $('#print-export-png');
  if (!chipsEl || !previewEl) return;

  const devicesEl = $('#print-devices');
  if (devicesEl) {
    devicesEl.replaceChildren(...allCheatsheetEntries().map(deviceCheck));
  }

  const entries = cheatsheetEntries();
  const orientation = resolveOrientation(entries.map(e => e.layout));
  const dims = paperDimensions(state.printPaper, orientation);

  chipsEl.replaceChildren(...PAPER_SIZES.map(p => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'sound-kind' + (p.id === state.printPaper ? ' on' : '');
    b.setAttribute('role', 'radio');
    b.setAttribute('aria-checked', String(p.id === state.printPaper));
    b.textContent = p.label;
    b.addEventListener('click', () => {
      state.printPaper = p.id;
      renderPrintModal();
    });
    return b;
  }));

  if (metaEl) {
    const orientText = dims.orientation === 'landscape' ? tr('横') : tr('縦');
    const pagesText = entries.length > 1 ? tr` / ${entries.length}ページ` : '';
    metaEl.textContent = `${dims.widthMm}×${dims.heightMm}mm (${orientText})${pagesText}`;
  }

  const saveBodyColors = () => {
    try { localStorage.setItem('padkey.cheatsheet.bodyColors.v1', JSON.stringify(state.printBodyColors)); } catch { /* ignore */ }
  };

  const blocks = entries.map((entry, idx) => {
    const block = document.createElement('div');
    block.className = 'print-page-block';

    const screenTheme = resolveDeviceTheme(entry.layout.id, entry.device.color);
    const activeColor = resolveCheatsheetBodyColor(state.printBodyColors[entry.device.id] ?? null, entry);

    const bar = document.createElement('div');
    bar.className = 'print-page-bar';
    const devLabel = document.createElement('span');
    devLabel.className = 'print-page-dev';
    devLabel.textContent = entry.device.name || entry.layout.name;
    bar.append(devLabel);

    const colorGroup = document.createElement('div');
    colorGroup.className = 'print-color-group';
    colorGroup.setAttribute('role', 'radiogroup');
    colorGroup.setAttribute('aria-label', tr`${devLabel.textContent}の色`);
    const activeTheme = cheatsheetTheme(activeColor, entry);

    const makeSwatch = (theme) => {
      const btn = document.createElement('button');
      btn.type = 'button';
      const on = (activeTheme?.id ?? null) === (theme?.id ?? null);
      btn.className = 'color-swatch' + (theme ? '' : ' is-mono') + (on ? ' on' : '');
      btn.setAttribute('role', 'radio');
      btn.setAttribute('aria-checked', String(on));
      btn.title = theme?.label ?? tr('白黒');
      btn.setAttribute('aria-label', btn.title);
      if (theme) {
        btn.style.background = `linear-gradient(135deg, ${theme.swatch[0]} 50%, ${theme.swatch[1]} 50%)`;
      }
      btn.addEventListener('click', () => {
        if (!theme) delete state.printBodyColors[entry.device.id];
        else {
          // The device's own colour keeps following the screen when it is changed there.
          state.printBodyColors[entry.device.id] = theme.id === screenTheme?.id
            ? SCREEN_BODY_COLOR
            : THEME_BODY_COLOR_PREFIX + theme.id;
        }
        saveBodyColors();
        renderPrintModal();
      });
      return btn;
    };
    colorGroup.append(makeSwatch(null));
    const themes = deviceThemesForLayout(entry.layout.id);
    if (themes.length > 0) {
      const colorLabel = document.createElement('span');
      colorLabel.className = 'print-controls-label';
      colorLabel.textContent = tr('デバイスカラー');
      const swatches = document.createElement('div');
      swatches.className = 'color-swatches';
      swatches.append(...themes.map(makeSwatch));
      colorGroup.append(colorLabel, swatches);
    }
    bar.append(colorGroup);

    const page = document.createElement('section');
    page.className = 'cheatsheet-page';
    page.style.aspectRatio = `${dims.widthMm} / ${dims.heightMm}`;
    page.append(buildCheatsheetPageSvg({
      profileName: entry.title,
      entry,
      sizeId: state.printPaper,
      orientation,
      bodyColor: activeColor,
      idPrefix: `preview-${idx}-`,
    }));

    block.append(bar, page);
    return block;
  });

  previewEl.replaceChildren(...blocks);
  if (okBtn) okBtn.disabled = entries.length === 0;
  if (exportBtn) exportBtn.disabled = entries.length === 0;
}

function showPrintModal(show) {
  if (show) stopRecording();
  const modal = $('#print-modal');
  if (!modal) return;
  closeMenu();
  if (show) {
    renderPrintModal();
  }
  modal.hidden = !show;
}

async function runPrintCheatsheet() {
  const sheet = $('#print-sheet');
  if (!sheet) return;
  const entries = cheatsheetEntries();
  if (entries.length === 0) return;

  const orientation = resolveOrientation(entries.map(e => e.layout));
  const dims = paperDimensions(state.printPaper, orientation);
  let styleEl = $('#print-page-style');
  if (!styleEl) {
    styleEl = document.createElement('style');
    styleEl.id = 'print-page-style';
    document.head.append(styleEl);
  }
  // Sized by the paper's aspect ratio from the full width, a hair shorter than one page: when WebKit
  // prints, neither vh (the window's height) nor mm (CSS px are not paper points) match the page.
  styleEl.textContent = buildPageRule(state.printPaper, orientation)
    + `\n@media print { #print-sheet .cheatsheet-page { height: auto; aspect-ratio: ${dims.widthMm} / ${(dims.heightMm * 0.99).toFixed(2)}; } }`;

  const pages = buildCheatsheetPages({
    entries,
    sizeId: state.printPaper,
    orientation,
    bodyColors: state.printBodyColors,
    idPrefixBase: 'print',
  });
  sheet.replaceChildren(...pages);
  await Promise.all([waitForEmbeddedImages(sheet), document.fonts.ready]);

  try {
    await backend.printWindow({
      widthMm: dims.widthMm,
      heightMm: dims.heightMm,
      landscape: dims.orientation === 'landscape',
    });
  } catch (e) {
    toast(tr`印刷を開けませんでした: ${e}`);
  }
}

async function runPrintSeals() {
  const sheet = $('#print-sheet');
  if (!sheet) return;
  const entries = sealEntries();
  const pages = layoutSealPages(entries, state.sealPaper, { shape: state.sealShape });
  if (pages.length === 0) return;

  const dims = sealPaperDimensions(state.sealPaper);
  let styleEl = $('#print-page-style');
  if (!styleEl) {
    styleEl = document.createElement('style');
    styleEl.id = 'print-page-style';
    document.head.append(styleEl);
  }
  styleEl.textContent = buildSealPageRule(state.sealPaper);

  const pageNodes = buildSealPages({
    pages,
    colorMode: state.sealColor,
    printSizing: true,
    idPrefixBase: 'seal-print',
  });
  sheet.replaceChildren(...pageNodes);
  await Promise.all([waitForEmbeddedImages(sheet), document.fonts.ready]);

  try {
    await backend.printWindow({
      widthMm: dims.widthMm,
      heightMm: dims.heightMm,
      landscape: false,
    });
  } catch (e) {
    toast(tr`印刷を開けませんでした: ${e}`);
  }
}

async function exportSealPngs() {
  const entries = sealEntries();
  // As chosen when it began: the choices can be changed while it runs.
  const { sealPaper, sealColor } = state;
  const pages = layoutSealPages(entries, sealPaper, { shape: state.sealShape });
  if (pages.length === 0) return;
  const exportBtn = $('#seal-export-png');
  if (exportBtn) exportBtn.disabled = true;
  try {
    const { widthPx, heightPx } = sealPaperPixels(sealPaper);
    const profileName = profileLabel(profile());
    const filenames = buildSealExportFilenames(profileName, pages, entries);
    const files = [];
    for (let i = 0; i < pages.length; i += 1) {
      const svg = buildSealPageSvg({
        page: pages[i],
        colorMode: sealColor,
        printSizing: false,
        idPrefix: `seal-export-${i}-`,
      });
      const pngBase64 = await renderPageSvgToPngBase64(svg, widthPx, heightPx, { transparent: false });
      files.push({ filename: filenames[i], pngBase64, embedPhys: true });
    }
    let saved = 0;
    for (let i = 0; i < files.length; i += 1) {
      const title = pages.length > 1
        ? tr`ラベル画像 (${i + 1}/${pages.length}) を保存`
        : tr('ラベル画像を保存');
      const savedPath = await backend.exportCheatsheetPngs(
        [files[i]],
        sanitizeFilePart(profileName, 'profile'),
        title,
      );
      if (savedPath) {
        saved += 1;
        log(tr`ラベル画像を保存しました (${savedPath})`, 'info');
      }
    }
    if (saved > 0) toast(tr`ラベル画像を保存しました (${saved}枚)`, { done: true });
  } catch (e) {
    toast(tr`画像を保存できませんでした: ${e}`);
  } finally {
    if (exportBtn) {
      exportBtn.disabled = layoutSealPages(sealEntries(), state.sealPaper, { shape: state.sealShape }).length === 0;
    }
  }
}

function openExportPngMenu(anchor) {
  const entries = cheatsheetEntries();
  if (entries.length === 0) return;
  openMenu(anchor, [
    { label: tr('シート全体'), action: () => exportCheatsheetPngs('paper') },
    { label: tr('デバイスのみ'), action: () => exportCheatsheetPngs('device') },
  ]);
}

async function exportCheatsheetPngs(mode = 'paper') {
  const entries = cheatsheetEntries();
  if (entries.length === 0) return;
  // As chosen when it began: the choices can be changed while it runs.
  const { printPaper } = state;
  const bodyColors = { ...state.printBodyColors };
  const exportBtn = $('#print-export-png');
  if (exportBtn) exportBtn.disabled = true;
  try {
    const isDeviceOnly = mode === 'device';
    const orientation = resolveOrientation(entries.map(e => e.layout));
    const paperPx = paperPixels(printPaper, orientation);
    const profileName = profileLabel(profile());
    const filenames = buildExportFilenames(profileName, entries, {
      suffix: isDeviceOnly ? '_device' : '',
    });
    const files = [];
    for (let i = 0; i < entries.length; i += 1) {
      const entry = entries[i];
      const activeColor = resolveCheatsheetBodyColor(bodyColors[entry.device.id] ?? null, entry);
      const screenTheme = cheatsheetTheme(activeColor, entry);
      let svg;
      let widthPx;
      let heightPx;
      if (isDeviceOnly) {
        ({ widthPx, heightPx } = deviceExportPixels(entry.layout, undefined, screenTheme));
        svg = buildCheatsheetDeviceSvg({
          entry,
          bodyColor: activeColor,
          idPrefix: `export-dev-${i}-`,
        });
      } else {
        ({ widthPx, heightPx } = paperPx);
        svg = buildCheatsheetPageSvg({
          profileName: entry.title,
          entry,
          sizeId: printPaper,
          orientation,
          bodyColor: activeColor,
          idPrefix: `export-${i}-`,
        });
      }
      const pngBase64 = await renderPageSvgToPngBase64(svg, widthPx, heightPx, {
        transparent: isDeviceOnly,
      });
      files.push({ filename: filenames[i], pngBase64, embedPhys: !isDeviceOnly });
    }
    // One save dialog per device, so each image gets the name typed for it.
    let saved = 0;
    for (let i = 0; i < files.length; i += 1) {
      const deviceName = entries[i].device.name || entries[i].layout.name;
      const savedPath = await backend.exportCheatsheetPngs(
        [files[i]],
        sanitizeFilePart(profileName, 'profile'),
        tr`${deviceName}のチートシート画像を保存`,
      );
      if (savedPath) {
        saved += 1;
        log(tr`チートシート画像を保存しました (${savedPath})`, 'info');
      }
    }
    if (saved > 0) toast(tr`チートシート画像を保存しました (${saved}枚)`, { done: true });
  } catch (e) {
    toast(tr`画像を保存できませんでした: ${e}`);
  } finally {
    if (exportBtn) exportBtn.disabled = cheatsheetEntries().length === 0;
  }
}

function permissionCard() {
  const card = document.createElement('div');
  card.className = 'perm';
  card.innerHTML = `<p>${tr('キーの送信やメニューの実行には、macOSの「アクセシビリティ」の許可が必要です')}</p><button class="btn-tonal">${tr('システム設定を開く')}</button>`;
  card.querySelector('button').addEventListener('click', () => requestPermission());
  return card;
}

function showPermissionModal(show) {
  const modal = $('#perm-modal');
  if (modal) modal.hidden = !show;
}

function dismissPermissionModal() {
  state.permDismissed = true;
  showPermissionModal(false);
}

function remindPermissionIfNeeded() {
  const modal = $('#perm-modal');
  const res = shouldRemindPermission({
    trusted: state.trusted,
    modalOpen: modal ? !modal.hidden : false,
    dismissed: state.permDismissed,
    reminded: state.permReminded,
  });
  state.permReminded = res.reminded;
  if (res.show) showPermissionModal(true);
}

async function requestPermission() {
  await backend.accessibility(true);
  waitForTrust();
}

let trustTimer = null;
function waitForTrust() {
  if (trustTimer) return;
  trustTimer = setInterval(async () => {
    if (await backend.accessibility(false)) {
      clearInterval(trustTimer);
      trustTimer = null;
      state.trusted = true;
      showPermissionModal(false);
      renderInspectorWhenIdle();
      log(tr('「アクセシビリティ」が許可されました'), 'info');
    }
  }, 1500);
}

let firstDevice = null;

/** Only until it was answered once. The name is that of the tutorial it took the place of: who has seen that has devices already. */
const wantsFirstDevice = () => !prefs.get('tutorialDone', false);

function showFirstDevice() {
  firstDevice = openFirstDevice($('#first-device-modal'), {
    now: () => ({ devices: instances(), layouts: state.layouts, ports: state.ports }),
    done: async answer => {
      firstDevice = null;
      prefs.set('tutorialDone', true);
      if (!state.trusted) showPermissionModal(true);
      if (!answer) return;
      try {
        if (Object.keys(answer.colors).length) await commitConfig(b => b.setDevices(withColors(instances(), answer.colors)));
      } catch (e) {
        toast(String(e));
      }
      state.shownId = answer.id;
      state.userPicked = true;
      state.selectedControl = null;
      refresh();
    },
  });
}

function firstControlLabel(layout) {
  const c = layout?.controls?.find(x => !x.inactive && x.kind !== 'knob');
  return c?.label || tr('最初のボタン');
}

function renderBanner() {
  const b = $('#banner');
  // Swap mode has a band of its own, over the same room above the figure.
  $('.stage').classList.toggle('is-swapping', state.swapMode);
  for (const id of ['#swap-title', '#swap-done']) $(id).hidden = !state.swapMode;
  if (state.swapMode) { b.hidden = true; return; }
  b.querySelector('.cancel').textContent = tr('キャンセル');
  if (state.learning) {
    const layout = state.layouts[state.learning];
    b.hidden = false;
    b.querySelector('.msg').textContent = tr`追加する${layout.name}の${firstControlLabel(layout)}を押してください`;
    b.querySelector('.act').hidden = true;
    return;
  }
  const again = instances().find(i => i.id === (state.relearn ?? state.stray));
  if (again) {
    b.hidden = false;
    b.querySelector('.msg').textContent = state.relearn
      ? tr`${firstControlLabel(state.layouts[again.layout])}を押してください`
      : tr`${again.name}のノート番号が変わっています`;
    b.querySelector('.act').textContent = tr('設定し直す');
    b.querySelector('.act').hidden = Boolean(state.relearn);
    return;
  }
  b.querySelector('.act').textContent = tr('追加');
  if (state.unmatched) {
    const u = state.unmatched;
    b.hidden = false;
    b.querySelector('.msg').textContent =
      tr`${u.layout.name}から、未登録のノート${u.note} (チャンネル${u.channel}) を受信しました。もう1台接続している場合は追加してください`;
    b.querySelector('.act').hidden = false;
    return;
  }
  const notice = shownFirmwareNotice();
  if (notice) {
    b.hidden = false;
    b.querySelector('.msg').textContent = notice.text;
    b.querySelector('.act').textContent = tr('説明ページを開く');
    if (notice.page) {
      const mark = iconSvg('external-link', 14);
      mark.classList.add('opens-out');
      mark.setAttribute('aria-hidden', 'true');
      b.querySelector('.act').append(mark);
    }
    b.querySelector('.act').hidden = !notice.page;
    b.querySelector('.cancel').textContent = tr('閉じる');
    return;
  }
  b.hidden = true;
}

/** Lights a control on the shown device. */
function flash(instanceId, controlId, dir, on) {
  if (instanceId !== state.shownId) return;
  const esc = CSS.escape(controlId);
  const targets = document.querySelectorAll(`#board [data-control="${esc}"], #board [data-ring-for="${esc}"]`);
  if (dir) {
    targets.forEach(t => t.classList.add('hit'));
    setTimeout(() => { targets.forEach(t => t.classList.remove('hit')); }, KNOB_FLASH_MS);
  } else {
    targets.forEach(t => t.classList.toggle('hit', on));
  }
}

function log(line, cls) {
  const ul = $('#log');
  const li = document.createElement('li');
  if (cls) li.className = cls;
  li.textContent = `${new Date().toLocaleTimeString('ja-JP', { hour12: false })}  ${line}`;
  li.title = li.textContent;
  ul.prepend(li);
  while (ul.children.length > LOG_MAX) ul.lastChild.remove();
}

// ---------- events from the backend ----------

/** Where the MASTER knob was when its settings were last opened; null until its unit tells. */
let masterSeen = null;
const MASTER_MOVED = 3; // less is not a turn: it shakes a little by itself

/** Turned, it opens its settings like any other knob. Not when it only tells where it is, just connected. */
function onMasterTurned(ev) {
  const isAsking = () => !!document.querySelector('#menu:not([hidden]), .modal-backdrop:not([hidden])');
  const { value } = ev.message, before = masterSeen?.port === ev.portId ? masterSeen.value : null;
  if (before !== null && Math.abs(value - before) < MASTER_MOVED) return;
  masterSeen = { port: ev.portId, value };
  if (before === null || !lcd.master || state.swapMode || state.learning || state.relearn || isAsking()) return;
  const inst = instances().find(i => !(i.unit && ev.unit && i.unit !== ev.unit) && isModelPort(state.layouts[i.layout], ev.portName)
    && state.layouts[i.layout].controls.some(c => c.id === MASTER));
  if (inst) jumpTo(inst.id, MASTER);
}

async function onMidi(ev) {
  const m = ev.message;
  if (m.kind === 'controlChange' && m.channel === 1 && m.controller === 102) onMasterTurned(ev);
  if (m.kind !== 'noteOn' && m.kind !== 'noteOff') return;
  const on = m.kind === 'noteOn';

  const unit = ev.unit ?? null;
  const relearning = on ? instances().find(i => i.id === state.relearn) : null;
  if (relearning && (relearning.unit ?? null) === unit && isModelPort(state.layouts[relearning.layout], ev.portName)) {
    // Asked for with the button of the banner: the next note of that unit is its first control.
    const layout = state.layouts[relearning.layout];
    state.relearn = null;
    try {
      const next = relearned(relearning, layout, m.channel, m.note);
      if (!await commitConfig(b => b.setDevices(instances().map(i => (i.id === next.id ? { ...i, shift: next.shift, channel: next.channel } : i))))) return;
      log(tr`${relearning.name}のノート番号を設定し直しました (${firstControlLabel(layout)} = ノート${m.note})`, 'info');
    } catch (e) {
      toast(String(e));
    }
    refresh();
    return;
  }

  if (state.learning && on) {
    const layout = state.layouts[state.learning];
    if (isModelPort(layout, ev.portName)) {
      // The first unit would answer for it.
      if (matchNote(instances(), state.layouts, state.index, ev.portName, m.channel, m.note, unit)?.instance) {
        toast(tr('追加済みのデバイスと同じノート番号です。ノート番号を変更して再接続してください'));
        return;
      }
      // A unit shifted by a few notes sends this for Pad 1 too, so the same one again is taken.
      if (isOtherControl(layout, m.note) && state.learnRefused !== m.note) {
        state.learnRefused = m.note;
        toast(tr`光っている${firstControlLabel(layout)}を押してください`);
        return;
      }
      const inst = learnInstance(instances(), layout, m.channel, m.note, profiles());
      state.learning = null;
      state.unmatched = null;
      try {
        if (!await commitConfig(b => b.setDevices([...instances(), inst]))) return;
        log(tr`${inst.name}を追加しました (${firstControlLabel(layout)} = ノート${m.note})`, 'info');
      } catch (e) {
        toast(String(e));
      }
      refresh();
      return;
    }
  }

  const hit = matchNote(instances(), state.layouts, state.index, ev.portName, m.channel, m.note, unit);
  // `bind`: the backend ties the unit to that device and tells with `devices-changed`.
  const target = hit?.instance ?? (hit?.control ? hit.bind : null);
  if (target) {
    if (on) jumpTo(target.id, hit.control.id);
    flash(target.id, hit.control.id, hit.dir, on);
    return;
  }
  if (on && (hit?.stray || hit?.bind)) {
    // Its unit, but not a note of its figure: the notes were changed on the unit.
    state.stray = (hit.stray ?? hit.bind).id;
    state.unmatched = null;
    // The banner is about that device: its tab is the one shown (not while something is typed or recorded, as `jumpTo`).
    const busy = state.recording || document.activeElement?.matches('input, textarea');
    if (state.stray !== state.shownId && !busy) {
      state.shownId = state.stray;
      state.userPicked = true;
      state.selectedControl = null;
      refresh();
    }
    renderBanner();
  }
  if (on && (hit?.newUnit || hit?.newKind)) askToAdd(hit).catch(e => toast(String(e)));
  if (hit && hit.unmatchedLayout && on) {
    state.unmatched = { layout: hit.unmatchedLayout, portName: ev.portName, channel: m.channel, note: m.note };
    renderBanner();
  }
  if (on) log(tr`${ev.portName} ch${m.channel} ノート${m.note}`, 'raw');
}

/**
 * Units and models (`askKey`) asked about since they were plugged in: once each, whatever the
 * answer. Kept outside the page, which is gone while the main window is closed.
 */
const askedToAdd = {
  all: () => prefs.get('askedToAdd', {}),
  add: key => prefs.set('askedToAdd', {
    ...stillAsked(prefs.get('askedToAdd', {}), state.layouts, state.ports),
    [key]: pluggedSince(key, state.layouts, state.ports),
  }),
  clear: () => prefs.set('askedToAdd', {}),
};

/** What was plugged in at least once with a device, or asked about (`metKey`). Kept after quitting. */
const metDevices = {
  all: () => prefs.get('metDevices', []),
  add: (...keys) => {
    const all = metDevices.all(), added = keys.filter(k => !all.includes(k));
    if (added.length) prefs.set('metDevices', [...all, ...added]);
  },
  addConnected: () => metDevices.add(...connectedKeys(instances(), state.layouts, state.ports)),
};

/** True from the question until its answer is kept: the window tells that it closed before that. */
let askingToAdd = false;

/** Adds a device and shows it. `unit`: the one it is tied to from the start. */
async function addDevice(layout, unit = null) {
  const inst = newInstance(instances(), layout, profiles(), { unit });
  if (!await commitConfig(b => b.setDevices([...instances(), inst]))) return;
  state.shownId = inst.id;
  state.userPicked = true;
  state.selectedControl = null;
  log(tr`${inst.name}を追加しました`, 'info');
  refresh();
}

/**
 * F-01: a signal from a unit or a model that has no device. Asks whether to add it, once
 * for as long as it stays plugged in: after a "no" it is asked about again the next time.
 * While the user turned that off (`confirmAdd`), here or in the settings, only about one that was
 * never plugged in before, once.
 */
async function askToAdd({ newUnit, newKind, unit }) {
  const layout = newUnit ?? newKind;
  const key = askKey(layout.id, newUnit ? unit : null);
  const always = prefs.get('confirmAdd', true);
  if (!shouldAsk({ newUnit, newKind, unit }, { always, asked: askedToAdd.all(), met: metDevices.all() }, state.layouts, state.ports)) return;
  // Not over another question: the next signal asks. Nor before the answer to this one is kept.
  if (askingToAdd || confirmResolve || document.querySelector('.modal-backdrop:not([hidden])')) return;
  askingToAdd = true;
  try {
    askedToAdd.add(key);
    metDevices.add(metKey(layout, unit));
    const nth = instances().filter(i => i.layout === layout.id).length + 1;
    const title = newUnit ? tr`${nth}台目の${layout.name}が接続されました` : tr`${layout.name}が接続されました`;
    // Turned off already, there is nothing left to turn off here.
    const isAdded = await askConfirm(title, tr('このデバイスをPattyに追加しますか？'), tr('追加'), { skippable: always, okIsMain: true, unprompted: true });
    if (always && $('#confirm-skip')?.checked) prefs.set('confirmAdd', false);
    if (isAdded) {
      await addDevice(layout, layout.match.byUnit ? unit : null);
    } else {
      askedToAdd.add(key); // plugged in again while the question was open: this was the answer to it
    }
  } finally {
    askingToAdd = false;
  }
  askAboutPlugged();
}

/**
 * F-01: asks about what is plugged in and has no device, as soon as it is seen (no signal needed).
 * Only where ports tell their unit: elsewhere the question waits for a signal, as before.
 */
/** The settings could not be read. It stays until it was seen. */
async function tellProblem(problem) {
  log(tr`設定ファイルを読み込めませんでした: ${problem}`, 'error');
  await askConfirm(tr('設定ファイルを読み込めませんでした'),
    tr('初期設定で起動しました。以前の設定は、設定変更後も「config.json.broken.bak」として残ります。書き出した設定があれば、設定の「読み込む…」から復元できます'), tr('閉じる'), { okOnly: true, unprompted: true });
  if (wantsFirstDevice()) showFirstDevice(); // not under the message
  askAboutPlugged();
}

function askAboutPlugged() {
  if (!state.config) return;
  metDevices.addConnected();
  if (!state.deviceUnits) return;
  for (const found of unknownPlugged(instances(), state.layouts, state.ports, metDevices.all())) {
    askToAdd(found).catch(e => toast(String(e)));
  }
}

/** A device the user deletes is not asked about right away because it is still plugged in. */
function forgetAsking(inst) {
  const last = !instances().some(i => i.layout === inst.layout && i.id !== inst.id);
  metDevices.addConnected();
  if (inst.unit) {
    askedToAdd.add(askKey(inst.layout, inst.unit));
    metDevices.add(askKey(inst.layout, inst.unit));
  }
  if (last) askedToAdd.add(askKey(inst.layout, null));
}

/** The device and the control of a binding, and which way the knob turns. */
function describeKey(bindingKey) {
  const name = describeControl(bindingKey);
  return bindingKey.endsWith(':cw') ? tr`${name} 右` : bindingKey.endsWith(':ccw') ? tr`${name} 左` : name;
}

function describeControl(bindingKey) {
  // Only the first slash: a control can have one in its name (PLAY/STOP).
  const slash = bindingKey.indexOf('/');
  const [instId] = ownerOfKey(bindingKey);
  const rest = bindingKey.slice(slash + 1);
  const inst = instances().find(i => i.id === instId);
  const [controlId] = rest.split(':');
  const c = inst && state.layouts[inst.layout].controls.find(x => x.id === controlId);
  return `${inst?.name ?? instId} ▸ ${c?.label ?? controlId}`;
}

function bindingForProfile(profileId, key) {
  return profiles().find(p => p.id === profileId)?.bindings[key] ?? null;
}

function onFired(ev) {
  remindPermissionIfNeeded();
  const b = bindingForProfile(ev.profile, ev.bindingKey);
  const action = ev.what === 'longPress' ? b?.longPress : b?.press;
  const what = { press: '', longPress: tr('長押し '), holdStart: tr('押し続け開始 '), holdEnd: tr('押し続け終了 ') }[ev.what] ?? '';
  const title = ev.what === 'longPress' ? b?.longLabel : b?.label;
  // The log is sent when something goes wrong; what a button types can be private.
  const did = action?.type === 'text' ? tr('テキスト') : actionText(action);
  const name = title ? `${title} (${did})` : did;
  if (ev.error) {
    log(tr`${describeKey(ev.bindingKey)}: 送信できませんでした — ${ev.error}`, 'error');
    if (!ev.quiet) toast(ev.error);
  } else {
    log(`${describeKey(ev.bindingKey)} → ${what}${name}`);
  }
}

// ---------- start ----------

/** Floating device picture: the switch above the board, and fresh pictures after every saved change. */
let flushFloat = async () => {};
let stopFloat = async () => {};
let resumeFloat = () => {};
let redrawFloat = () => {};
async function setupFloat() {
  const btn = $('#float-btn');
  if (!btn) return;
  // Listens before it asks, so a switch in between is not missed.
  let told = null;
  let show = next => { told = next; };
  await tauri.event.listen('float-state', e => show(e.payload));
  const initial = await backend.floatState();
  if (!initial) return;
  let config = state.config;
  const sync = createFloatSync({
    getConfig: () => config,
    loadIcons: async ids => (ids.length ? await backend.getIconImages(ids) : {}),
    sendDevices: (devices, ids) => backend.setFloatDevices(devices, ids),
    sendImage: (...image) => backend.setFloatImage(...image),
    onError: e => log(tr`チートシートを表示できませんでした: ${e}`, 'error'),
    picture: (cfg, device, profileId, icons) => {
      const layout = state.layouts[device.layout];
      if (!layout) return null;
      const entry = {
        device,
        layout,
        masterSets: masterLines(cfg),
        assigned: key => {
          const binding = floatBinding(cfg, profileId, `${device.id}/${key}`);
          return printDisplayEntry(binding, actionText, id => (id ? icons[id] ?? null : null), { textOnly: isKnobKey(key), showNoAction: true });
        },
      };
      const svg = buildCheatsheetDeviceSvg({ entry, bodyColor: SCREEN_BODY_COLOR, idPrefix: 'float-', largeIcons: true, largeText: true });
      const theme = resolveDeviceTheme(layout.id, device.color);
      const { widthPx, heightPx } = deviceExportPixels(layout, FLOAT_LONG_EDGE_PX, theme);
      const drawnAs = inPreset(device.id, usedPreset(cfg.profiles.find(p => p.id === profileId), device.id));
      return {
        key: `${drawnAs}\0${new XMLSerializer().serializeToString(svg)}`,
        drawnAs,
        hits: floatHits(svg, device.id, entry.assigned, theme),
        screen: floatScreen(svg, layout),
        render: () => renderPageSvgToPngBase64(svg, widthPx, heightPx, { transparent: true }),
      };
    },
  });
  flushFloat = sync.flush;
  stopFloat = sync.stop;
  resumeFloat = sync.resume;
  redrawFloat = sync.changed;
  for (const name of ['setBinding', 'setBindings', 'setProfiles', 'setDevices', 'setMasterSwitch']) {
    const save = backend[name];
    backend[name] = async (...args) => {
      const next = await save(...args);
      if (next) { config = next; sync.changed(); renderFloatSwitch(); }
      return next;
    };
  }
  let view = initial;
  // While this window is in front, the sheets show the profile that is open here.
  let toldProfile = null;
  const showOpenProfile = () => {
    if (!document.hasFocus() || toldProfile === state.profile) return;
    toldProfile = state.profile;
    backend.showOpenProfile(state.profile).catch(e => log(tr`チートシートを表示できませんでした: ${e}`, 'error'));
  };
  window.addEventListener('blur', () => { toldProfile = null; });
  window.addEventListener('focus', showOpenProfile);
  renderFloatSwitch = () => {
    showOpenProfile();
    const id = shown()?.id;
    const devices = config?.devices ?? [];
    btn.hidden = !devices.some(d => d.id === id);
    btn.setAttribute('aria-checked', String(floatShows(view, devices, id)));
  };
  show = next => {
    view = next;
    renderFloatSwitch();
    sync.setOn(view.on);
  };
  btn.addEventListener('click', async () => {
    const id = shown()?.id;
    if (!id) return;
    try {
      await backend.setFloatDevice(id, btn.getAttribute('aria-checked') !== 'true', state.profile);
    } catch (e) {
      toast(String(e));
    }
  });
  show(told ?? initial);
}

/** Writes everything that was typed or could not be written before. Resolves to whether nothing is left unsaved. */
async function saveEverything() {
  let saved = true;
  try {
    const failedBefore = failedCommits;
    // These are saved when they are left.
    if (document.activeElement?.matches('#wip-account-name, #long-press-sec')) document.activeElement.blur();
    leaveTypedField();
    flushAllTitleFields({ includeComposing: true });
    await enqueueBindingSave.flushAll();
    saved = await unsavedEdits.retry(enqueueBindingSave) && failedCommits === failedBefore;
  } catch (e) {
    // The app quits all the same, but an update, an export and an import wait.
    console.error('could not save everything:', e);
    saved = false;
  }
  return saved;
}

/** While the settings are replaced the window stays: this page is what restarts Patty after it. */
let importing = false;

async function listenForClose() {
  let closing = false;
  /** An edit that never gets through must not keep the window open for good: closing again soon after drops it. */
  const CLOSE_AGAIN_MS = 30_000;
  let refusedAt = -Infinity;
  await tauri.event.listen('save-before-close', async () => {
    if (closing) return;
    if (importing) {
      await tauri.core.invoke('close_main_refused').catch(() => {});
      return;
    }
    closing = true;
    // Saving can take a while: the watch in Rust waits longer once it knows.
    // A half made action goes with the window, as switching buttons drops it.
    tauri.core.invoke('close_main_saving').catch(() => {});
    try {
      if (!await saveEverything() && performance.now() - refusedAt > CLOSE_AGAIN_MS) {
        refusedAt = performance.now();
        throw new Error(tr('設定の変更を保存できませんでした。Pattyのウィンドウを閉じると変更した内容が失われます'));
      }
      document.body.inert = true;
      await flushFloat();
      // A sound that cannot be stopped must not keep the window open.
      await tauri.core.invoke('preview_sound', { id: null }).catch(e => console.warn('preview stop failed:', e));
      if (importing) {
        document.body.inert = false;
        closing = false;
        await tauri.core.invoke('close_main_refused').catch(() => {});
        return;
      }
      await tauri.core.invoke('close_main');
    } catch (e) {
      document.body.inert = false;
      closing = false;
      await tauri.core.invoke('close_main_refused').catch(() => {});
      toast(String(e));
    }
  });
  await tauri.event.listen('app-before-quit', async ({ payload: { id } }) => {
    const saved = await saveEverything();
    // The cheat sheet pictures follow the last edit even when Patty quits right after it.
    await flushFloat().catch(e => console.warn('float flush before quit failed:', e));
    try {
      await tauri.core.invoke('confirm_quit', { id, saved });
    } catch {
      // Rust-side timeout guarantees exit if invoke fails.
    }
  });
}

async function main() {
  reportPageStep('script');
  if (tauri) await listenForClose();
  for (const id of LAYOUT_IDS) {
    const res = await fetch(`layouts/${id}.json`);
    if (!res.ok) throw new Error(`layout ${id} could not be loaded (${res.status})`);
    state.layouts[id] = await res.json();
  }
  reportPageStep('layouts');
  if (tauri) {
    try {
      soundVolume = readVolume(await tauri.core.invoke('sound_volume'));
    } catch (e) {
      console.warn('sound_volume failed:', e);
    }
  }
  const view = await backend.getConfig();
  reportPageStep('config');
  state.config = view.config;
  state.configPath = view.path;
  setHome(view.home);
  // Reopen on the profile that was being edited last time (falls back to common if it is gone).
  const lastProfile = prefs.get('profile', 'common');
  if (state.config.profiles?.some(p => p.id === lastProfile)) state.profile = lastProfile;
  // Likewise, show the device that was on screen last time.
  const lastDevice = prefs.get('device', null);
  if (lastDevice && state.config.devices?.some(d => d.id === lastDevice)) {
    state.shownId = lastDevice;
    state.userPicked = true;
  }
  state.trusted = await backend.accessibility(false);
  $('#perm-why').textContent = tr('ボタンを押したときに、ショートカットなどを\nほかのアプリケーションへ送るために使用します');
  $('#perm-later')?.addEventListener('click', () => dismissPermissionModal());
  $('#perm-allow')?.addEventListener('click', () => requestPermission());
  if (!state.trusted) {
    // After the first screen, where there is one.
    if (!wantsFirstDevice()) showPermissionModal(true);
    waitForTrust();
  }

  $('#banner .act').addEventListener('click', () => {
    if (!state.stray && !state.unmatched) {
      if (shownFirmwareNotice()?.page) tauri?.core.invoke('open_firmware_page').catch(e => toast(String(e)));
      return;
    }
    if (state.stray) {
      state.relearn = state.stray;
      state.stray = null;
      if (state.shownId !== state.relearn) {
        state.shownId = state.relearn;
        state.userPicked = true;
        state.selectedControl = null;
        refresh();
      }
    } else {
      state.learning = state.unmatched.layout.id;
      state.learnRefused = null;
    }
    state.unmatched = null;
    renderStage();
    renderBanner();
  });
  const leaveModes = () => {
    state.swapMode = false;
    state.learning = null;
    state.unmatched = null;
    state.stray = null;
    state.relearn = null;
    renderStage();
    renderBanner();
  };
  // Only this: what the banner says stays, and is seen again.
  $('#swap-done').addEventListener('click', () => {
    state.swapMode = false;
    renderStage();
    renderBanner();
  });
  $('#banner .cancel').addEventListener('click', () => {
    if (!state.learning && !state.unmatched && !state.stray && !state.relearn && shownFirmwareNotice()) {
      firmware.closed = firmware.name;
      if (staysClosed(firmware.kind)) prefs.set('firmwareSkipped', firmware.name);
      renderBanner();
      return;
    }
    leaveModes();
  });
  $('#swap-mode-btn')?.addEventListener('click', () => {
    stopRecording();
    state.swapMode = !state.swapMode;
    if (state.swapMode) { state.learning = null; state.relearn = null; } // it waits for a pad, and the banner that says so is hidden
    renderStage();
    renderBanner();
  });

  // Device "..." menu (rename / delete currently shown device)
  let renaming = null;
  const showRenameModal = next => {
    if (next) stopRecording();
    const modal = $('#rename-modal');
    const input = $('#rename-input');
    if (!modal || !input) return;
    renaming = next;
    modal.hidden = !next;
    if (!next) return;
    $('#rename-title').textContent = tr`${next.what}を変更`;
    $('#rename-label').textContent = next.what;
    input.maxLength = next.max;
    input.value = next.name;
    input.focus();
    input.select();
  };
  const submitRename = async () => {
    const now = renaming, name = $('#rename-input')?.value.trim();
    if (!now || !name) return;
    try {
      const shown = await commitConfig(b => now.write(b, name));
      showRenameModal(null);
      if (!shown) return;
      log(tr`${now.what}を「${name}」に変更しました`, 'info');
      refresh();
    } catch (e) {
      toast(String(e));
    }
  };
  $('#rename-cancel')?.addEventListener('click', () => showRenameModal(null));
  $('#rename-ok')?.addEventListener('click', submitRename);
  $('#rename-input')?.addEventListener('keydown', e => { if (e.key === 'Enter' && !isImeKey(e)) submitRename(); });
  onBackdropClick('rename-modal', () => showRenameModal(null));
  $('#confirm-cancel')?.addEventListener('click', () => closeConfirmModal(false));
  $('#confirm-ok')?.addEventListener('click', () => closeConfirmModal(true));
  onBackdropClick('confirm-modal', () => closeConfirmModal(false));
  $('#profile-source-cancel').addEventListener('click', () => closeProfileSourceModal());
  onBackdropClick('profile-source-modal', () => closeProfileSourceModal());

  openDeviceMenuFor = (anchor, inst) => {
    const canDelete = instances().length > 1;
    const themes = deviceThemesForLayout(inst.layout);
    const activeTheme = resolveDeviceTheme(inst.layout, inst.color);
    const menuItems = [];
    if (themes.length > 0) {
      menuItems.push({
        colorSwatches: themes.map(t => ({
          label: t.label,
          colors: t.swatch,
          active: activeTheme?.id === t.id,
          action: async () => {
            try {
              if (await commitConfig(b => b.setDevices(instances().map(d => (d.id === inst.id ? { ...d, color: t.id } : d))))) renderStage();
            } catch (err) {
              toast(String(err));
            }
          },
        })),
      });
      menuItems.push({ divider: true });
    }
    menuItems.push(
      { label: tr`「${inst.name}」の名前を変更…`, action: () => showRenameModal({
        what: tr('デバイス名'), name: inst.name, max: 16,
        write: (b, name) => b.setDevices(instances().map(i => (i.id === inst.id ? { ...i, name } : i))),
      }) },
      { divider: true },
      {
        label: tr`「${inst.name}」を削除`,
        danger: true,
        disabled: !canDelete,
        action: async () => {
          stopRecording();
          const ok = await askConfirm(
            tr('デバイスを削除'),
            tr`デバイス「${inst.name}」を削除しますか？`,
          );
          if (!ok) return;
          try {
            forgetAsking(inst);
            if (!await commitConfig(b => b.setDevices(instances().filter(i => i.id !== inst.id)))) return;
            if (state.shownId === inst.id) {
              state.selectedControl = null;
              state.userPicked = false;
            }
            // One added later may get the same id.
            for (const key of [...state.drafts.keys()]) if (ownerOfKey(key)[0] === inst.id) state.drafts.delete(key);
            log(tr`デバイス「${inst.name}」を削除しました`, 'info');
            refresh();
          } catch (err) {
            toast(String(err));
          }
        },
      },
    );
    openMenu(anchor, menuItems);
  };

  $('#add-device').addEventListener('click', e => {
    const has = id => instances().some(i => i.layout === id);
    const add = layout => addDevice(layout).catch(err => toast(String(err)));
    const { fm1, 'smc-pad-pocket': smc } = state.layouts;
    // Where ports tell no unit (Windows), a second pad is told apart by its notes: learned from its Pad 1.
    const learn = () => { state.swapMode = false; state.learning = smc.id; state.learnRefused = null; renderStage(); renderBanner(); };
    openMenu(e.currentTarget, [
      { label: fm1.name, disabled: has(fm1.id), action: () => add(fm1) },
      { label: smc.name, action: () => (state.deviceUnits || !has(smc.id) ? add(smc) : learn()) },
    ]);
  });
  $('#profile-btn').addEventListener('click', e => { stopRecording(); openProfileMenu(e.currentTarget); });
  // Not the countdowns: "試す" asks the user to bring another app to the front, which blurs this window.
  window.addEventListener('blur', () => { state.recording?.abort(); state.recording = null; });
  document.addEventListener('click', e => { if (!e.target.closest('#menu, [aria-haspopup="menu"]')) closeMenu(); });
  const setLogboxVisible = visible => {
    const lb = $('#logbox');
    if (lb) {
      lb.hidden = !visible;
      if (visible) lb.open = true;
    }
    const cb = $('#settings-show-log');
    if (cb) cb.checked = visible;
    prefs.set('showLog', visible);
  };

  const showLanguages = ({ language, systemLanguage }) => {
    $('#settings-language').replaceChildren(...inOrder(systemLanguage).map(({ id, name }) => {
      const label = document.createElement('label'), radio = document.createElement('input'), chip = document.createElement('span');
      Object.assign(radio, { className: 'chip-radio', type: 'radio', name: 'language', value: id, checked: id === language });
      Object.assign(chip, { className: 'chip-filter', textContent: name, lang: id });
      label.append(radio, chip);
      return label;
    }));
  };

  const syncSettingsModal = async () => {
    const ms = state.config?.longPressMs ?? 350;
    const secInput = $('#long-press-sec');
    if (secInput) secInput.value = String(Number((ms / 1000).toFixed(2)));
    $('#wip-account-name').value = state.config?.wipAccountName ?? '';
    const cbLog = $('#settings-show-log');
    const lb = $('#logbox');
    if (cbLog && lb) cbLog.checked = !lb.hidden;
    const cbClear = $('#settings-confirm-clear');
    if (cbClear) cbClear.checked = !!prefs.get('confirmClear', true);
    const cbAdd = $('#settings-confirm-add');
    if (cbAdd) cbAdd.checked = !!prefs.get('confirmAdd', true);
    try {
      const s = await backend.getAppSettings?.();
      if (s) {
        const cbAuto = $('#settings-autostart');
        if (cbAuto) cbAuto.checked = !!s.autostart;
        const dockRow = $('#settings-dock-row');
        const cbDock = $('#settings-show-dock');
        if (dockRow) dockRow.hidden = !s.isMacos;
        if (cbDock) cbDock.checked = !!s.showInDock;
        const verEl = $('#settings-version');
        if (verEl && s.version) verEl.textContent = `Patty v${s.version}`;
        showLanguages(s);
      }
    } catch {
      /* ignore */
    }
  };

  /** Offered only for an FM-1 whose firmware has them. */
  const syncLeds = async () => {
    try {
      const mode = tauri ? await tauri.core.invoke('led_mode') : 'off';
      $('#settings-led').hidden = !mode;
      for (const radio of document.querySelectorAll('[name="led-mode"]')) radio.checked = radio.value === mode;
    } catch (e) {
      log(tr`LEDライトの状態を取得できませんでした: ${e}`, 'error');
    }
  };
  tauri?.event.listen('led-status', syncLeds);

  /** What the connected FM-1 answered; a dash without one. */
  const syncFirmware = async () => {
    try {
      $('#settings-firmware').textContent = (tauri && await tauri.core.invoke('fm1_firmware')) || '—';
    } catch (e) {
      log(tr`ファームウェアのバージョンを取得できませんでした: ${e}`, 'error');
    }
  };
  tauri?.event.listen('lcd-status', syncFirmware);
  // One after another: at the same time the device could end up with one and the file with another.
  let ledSaved = Promise.resolve();
  $('#settings-language').addEventListener('change', async e => {
    const language = e.target.value;
    try {
      const message = tr('Pattyを再起動します');
      if (await askRestart(tr('言語を変更しますか？'), message, tr('再起動'))) {
        if (!await saveEverything()) throw new Error(tr('保存できていない変更があります'));
        await backend.setLanguage(language);
        return;
      }
    } catch (err) {
      toast(tr`言語を変更できませんでした: ${err}`);
    }
    syncSettingsModal();
  });
  $('#settings-led .led-modes').addEventListener('change', e => {
    const mode = e.target.value;
    ledSaved = ledSaved.then(async () => {
      try {
        await tauri?.core.invoke('set_led_mode', { mode });
      } catch (err) {
        toast(tr`LEDライトを保存できませんでした: ${err}`);
      }
    });
  });

  const showSettingsModal = show => {
    if (show) stopRecording();
    const modal = $('#settings-modal');
    if (!modal) return;
    if (show) {
      closeMenu();
      $('#settings-dev').open = !$('#logbox').hidden; // folded, but not over something that is on
      syncSettingsModal();
      syncLeds();
      syncFirmware();
    }
    modal.hidden = !show;
  };

  $('#settings-btn')?.addEventListener('click', () => showSettingsModal(true));
  $('#settings-close')?.addEventListener('click', () => showSettingsModal(false));
  $('#settings-done')?.addEventListener('click', () => showSettingsModal(false));
  onBackdropClick('settings-modal', () => showSettingsModal(false));

  $('#print-close')?.addEventListener('click', () => showPrintModal(false));
  $('#print-cancel')?.addEventListener('click', () => showPrintModal(false));
  onBackdropClick('print-modal', () => {
    const menu = $('#menu');
    if (menu && !menu.hidden) { closeMenu(); return; }
    showPrintModal(false);
  });
  $('#print-ok')?.addEventListener('click', () => {
    if (state.printMode === 'seal') runPrintSeals();
    else runPrintCheatsheet();
  });
  $('#seal-export-png')?.addEventListener('click', () => exportSealPngs());
  $('#print-export-png')?.addEventListener('click', e => openExportPngMenu(e.currentTarget));
  $('#print-mode-cheatsheet')?.addEventListener('click', () => {
    closeMenu();
    state.printMode = 'cheatsheet';
    renderPrintModal();
  });
  $('#print-mode-seal')?.addEventListener('click', () => {
    closeMenu();
    state.printMode = 'seal';
    renderPrintModal();
  });
  // Debug builds only send this (PATTY_DEBUG_PRINT): opens the print panel without clicking.
  window.addEventListener('patty-debug-print', () => { showPrintModal(true); runPrintCheatsheet(); });

  const saveLongPressMs = async ms => {
    const clamped = Math.min(2000, Math.max(150, Math.round(ms)));
    const secInput = $('#long-press-sec');
    if (secInput) secInput.value = String(Number((clamped / 1000).toFixed(2)));
    try {
      if (!await commitConfig(b => b.setLongPressMs(clamped))) return;
      log(tr`長押しの判定時間を${(clamped / 1000).toFixed(2)}秒に変更しました`, 'info');
    } catch (e) {
      toast(String(e));
      syncSettingsModal();
    }
  };

  $('#wip-account-name')?.addEventListener('change', async e => {
    try {
      await commitConfig(b => b.setWipAccountName(e.target.value));
    } catch (error) {
      toast(String(error));
      e.target.value = state.config?.wipAccountName ?? '';
    }
  });
  $('#long-press-sec')?.addEventListener('change', e => {
    const sec = Number(e.target.value);
    if (!Number.isFinite(sec)) { syncSettingsModal(); return; }
    saveLongPressMs(sec * 1000);
  });
  for (const [id, move] of [['#long-press-up', 'stepUp'], ['#long-press-down', 'stepDown']]) {
    $(id)?.addEventListener('click', () => {
      const input = $('#long-press-sec');
      input[move]();
      input.dispatchEvent(new Event('change'));
    });
  }
  $('#long-press-reset')?.addEventListener('click', () => saveLongPressMs(350));
  $('#settings-autostart')?.addEventListener('change', async e => {
    try {
      const next = await backend.setAutostart(e.target.checked);
      e.target.checked = !!next;
    } catch (err) {
      toast(String(err));
      syncSettingsModal();
    }
  });
  $('#settings-show-dock')?.addEventListener('change', async e => {
    try {
      const next = await backend.setShowInDock(e.target.checked);
      undo.clear();
      if (next) state.config = next;
    } catch (err) {
      toast(String(err));
      syncSettingsModal();
    }
  });
  $('#settings-show-log')?.addEventListener('change', e => setLogboxVisible(e.target.checked));
  $('#settings-confirm-clear')?.addEventListener('change', e => prefs.set('confirmClear', e.target.checked));
  $('#settings-confirm-add')?.addEventListener('change', e => {
    prefs.set('confirmAdd', e.target.checked);
    if (e.target.checked) askedToAdd.clear(); // what is plugged in now is asked about once the settings close
  });
  $('#settings-export')?.addEventListener('click', async () => {
    try {
      if (!await saveEverything()) throw new Error(tr('保存できていない変更があるため、書き出せませんでした'));
      const path = await backend.exportConfig?.();
      if (path) log(tr`設定を書き出しました (${path})`, 'info');
    } catch (e) {
      toast(String(e));
    }
  });
  $('#settings-import')?.addEventListener('click', async () => {
    try {
      if (!await backend.pickImportConfig?.()) return;
      const { problem } = await backend.getConfig();
      const message = problem
        ? tr('すべての設定を置き換え、Pattyを再起動します。起動時に読み込めなかった設定ファイルは「config.json.broken.bak」として残ります')
        : tr('すべての設定を置き換え、Pattyを再起動します。現在の設定はbackupsフォルダに残ります');
      if (!await askRestart(tr('設定を読み込みますか？'), message, tr('読み込む'))) return;
      importing = true;
      // They belong in the backup.
      if (!await saveEverything()) throw new Error(tr('保存できていない変更があります'));
      await stopFloat();
      const next = await backend.importConfig().catch(e => {
        resumeFloat();
        throw e;
      });
      unsavedEdits.forget();
      // The settings are in their files now: this page is out of date and must not write any of its own.
      try {
        await setVolume(next.soundVolume);
        localStorage.setItem('padkey.confirmClear', JSON.stringify(next.confirmClear));
      } catch (e) {
        console.error('could not take over the volume and the confirmation:', e);
      }
      await tauri.core.invoke('restart_after_import');
    } catch (e) {
      importing = false;
      toast(String(e).startsWith(tr('読み込めませんでした。')) ? String(e) : tr`読み込めませんでした。${e}。保存先を確認してください`);
    }
  });
  $('#settings-help').addEventListener('click', async () => {
    try {
      await backend.openHelp?.();
    } catch (e) {
      toast(String(e));
    }
  });
  $('#settings-about')?.addEventListener('click', async () => {
    try { await backend.showAbout?.(); } catch (err) { toast(String(err)); }
  });
  $('#settings-check-update')?.addEventListener('click', async e => {
    const btn = e.currentTarget;
    const statusEl = $('#settings-update-status');
    if (!statusEl) return;
    btn.disabled = true;
    statusEl.className = 'settings-update-status';
    statusEl.textContent = tr('最新バージョンを確認中…');
    statusEl.hidden = false;
    try {
      const info = await backend.checkUpdate();
      showUpdateInfo(info);
      if (!info.hasUpdate) statusEl.textContent = tr`Pattyは現在最新バージョンです (v${info.current})`;
    } catch (err) {
      statusEl.className = 'settings-update-status error';
      statusEl.textContent = String(err);
    } finally {
      btn.disabled = false;
    }
  });

  document.addEventListener('keydown', e => {
    if (e.key === 'Escape' && !state.recording && !isImeKey(e)) {
      if (cancelCountdown()) return;
      const menu = $('#menu');
      if (menu && !menu.hidden) { closeMenu(); return; }
      const cModal = $('#confirm-modal');
      if (cModal && !cModal.hidden) { closeConfirmModal(false); return; }
      if (!$('#profile-source-modal').hidden) { closeProfileSourceModal(); return; }
      if (!$('#update-modal').hidden) { updates?.close(); return; }
      const rModal = $('#rename-modal');
      if (rModal && !rModal.hidden) { showRenameModal(null); return; }
      const pModal = $('#print-modal');
      if (pModal && !pModal.hidden) { showPrintModal(false); return; }
      const sModal = $('#settings-modal');
      if (sModal && !sModal.hidden) { showSettingsModal(false); return; }
      if (firstDevice) { firstDevice.later(); return; }
      const modal = $('#perm-modal');
      if (modal && !modal.hidden) { dismissPermissionModal(); return; }
      if (state.swapMode && !typesText(e.target)) {
        state.swapMode = false;
        renderStage();
        renderBanner();
      }
    }
    const way = undoKey(e, state.isMacos);
    // Not behind a dialog, where what it changes is not in sight.
    if (way && !state.recording && !isImeKey(e) && !typesText(e.target) && !document.querySelector('.modal-backdrop:not([hidden])')) {
      e.preventDefault();
      if (!e.repeat) runUndo(way);
      return;
    }
    if ((e.metaKey || e.ctrlKey) && e.key === ',' && !state.recording) {
      e.preventDefault();
      const sModal = $('#settings-modal');
      showSettingsModal(sModal ? sModal.hidden : true);
    }
  });

  const showLog = new URLSearchParams(location.search).has('log') || !!prefs.get('showLog', false);
  setLogboxVisible(showLog);
  const savedShape = prefs.get('sealShape', DEFAULT_SEAL_SHAPE);
  state.sealShape = SEAL_SHAPES.some(s => s.id === savedShape) ? savedShape : DEFAULT_SEAL_SHAPE;

  const applyPlatformLabels = isMacos => {
    state.isMacos = isMacos;
    setIsMacos(isMacos);
    const settingsBtn = $('#settings-btn');
    if (settingsBtn) settingsBtn.title = isMacos ? tr('設定 (⌘,)') : tr('設定 (Ctrl+,)');
    // Mac app only: the page draws the title bar behind the window's own buttons. Windows keeps the native one.
    const ownTitlebar = isMacos && Boolean(tauri);
    $('#titlebar').hidden = !ownTitlebar;
    document.body.classList.toggle('own-titlebar', ownTitlebar);
  };
  applyPlatformLabels(isMacosPlatform());
  watchModals(document.body, () => { askAboutPlugged(); });
  blockBrowserKeys(isMacosPlatform);
  try {
    const initialSettings = await backend.getAppSettings?.();
    if (initialSettings && typeof initialSettings.isMacos === 'boolean') {
      applyPlatformLabels(initialSettings.isMacos);
    }
    setIsJisKeyboard(initialSettings?.isJisKeyboard);
    state.deviceUnits = Boolean(initialSettings?.deviceUnits);
  } catch (e) {
    console.warn('getAppSettings failed:', e);
  }

  setupList();
  // Heard from before the list is asked for: what is plugged in meanwhile is told only once.
  let newerPorts = null, drawn = false;
  const onPorts = ports => { state.ports = ports; if (!ports.some(p => p.id === masterSeen?.port)) masterSeen = null; refresh({ preserveComposingInspector: true }); askAboutPlugged(); };
  await tauri?.event.listen('ports', e => { if (drawn) onPorts(e.payload); else newerPorts = e.payload; });
  state.ports = await backend.ports();
  refresh();
  if (view.problem) tellProblem(view.problem);
  else if (wantsFirstDevice()) showFirstDevice();
  reportPageStep('drawn');
  if (!tauri) {
    log(tr('Pattyの外で開いているため、MIDIは受け取れません (設定は保存されません)'), 'info');
    return;
  }
  drawn = true;
  if (newerPorts) onPorts(newerPorts);
  askAboutPlugged();
  await tauri.event.listen('midi', e => onMidi(e.payload));
  await tauri.event.listen('master-turned', e => followMaster(e.payload));
  followMaster(await tauri.core.invoke('master_turn'));
  await tauri.event.listen('fired', e => onFired(e.payload));
  // F-01: the backend tied a device to the unit its first signal came from.
  await tauri.event.listen('devices-changed', e => {
    state.config = { ...state.config, ...e.payload };
    refresh({ preserveComposingInspector: true });
    askAboutPlugged();
  });
  await tauri.event.listen('wip-account-named', e => {
    if (!state.config) return;
    state.config.wipAccountName = e.payload;
    const field = $('#wip-account-name');
    if (field && document.activeElement !== field) field.value = e.payload;
  });
  await tauri.event.listen('config-io', e => {
    if (e.payload?.log) log(e.payload.log, 'info');
    if (e.payload?.error) toast(String(e.payload.error));
  });
  // What a window says of itself is newer than the answer to the first question.
  const follow = async (event, command, apply) => {
    let told = false;
    await tauri.event.listen(event, e => { told = true; apply(e.payload); });
    const open = await tauri.core.invoke(command);
    if (!told) apply(open);
  };
  await follow('wip-state', 'wip_state', open => coverFor('wip', open));
  // Tray 「設定…」: the flag is taken here too, in case the window was recreated before this listener existed.
  const openSettingsFromTray = async () => {
    let pending = false;
    try {
      pending = await tauri.core.invoke('take_open_settings');
    } catch (e) {
      console.warn('take_open_settings failed:', e);
      return;
    }
    if (!pending) return;
    stopRecording();
    showSettingsModal(true);
  };
  await tauri.event.listen('open-settings', () => { openSettingsFromTray(); });
  // Tray 「開く」 on a closed window: the profile of the app the user was in (A-05).
  const openProfileFromTray = async () => {
    let id = null;
    try {
      id = await tauri.core.invoke('take_open_profile');
    } catch (e) {
      console.warn('take_open_profile failed:', e);
      return;
    }
    if (!id || id === state.profile || !profiles().some(p => p.id === id)) return;
    // Something was left open or half made when the window was closed: it belongs to the profile on screen.
    const inst = shown(), here = inst && `${ownerOf(inst)}/`;
    const isKept = ([key, draft]) => {
      const [k, slot] = key.split('|');
      return sameAction(draft, bindingOf(k)?.[`${slot}Draft`]);
    };
    if ([...state.drafts].some(d => here && d[0].startsWith(here) && !isKept(d)) || document.querySelector('.modal-backdrop:not([hidden])')) return;
    switchProfile(id);
  };
  await tauri.event.listen('open-profile', () => { openProfileFromTray(); });
  openProfileFromTray();
  await tauri.event.listen('update-step', e => updates?.step(e.payload));
  await tauri.event.listen('open-update', () => { openUpdateFromTray(); });
  const readUpdate = async () => {
    const info = await tauri.core.invoke('latest_check');
    if (!info) return;
    showUpdateInfo(info);
    await openUpdateFromTray();
    if (info.critical && theUpdateWindow().offer(info.latest)) await tauri.core.invoke('update_offered');
  };
  await tauri.event.listen('update-checked', () => { readUpdate().catch(e => console.warn('update check read failed:', e)); });
  // The cheat sheet first: a failed update check must not stop it.
  await setupFloat();
  await readUpdate().catch(e => console.warn('update check read failed:', e));
  await follow('lcd-window', 'lcd_window_open', open => {
    lcd.open = open;
    document.querySelector('.lcd-button')?.classList.toggle('selected', open);
    coverFor('lcd', open);
  });
  await setupLcd().catch(e => log(tr`ディスプレイの準備ができませんでした: ${e}`, 'error'));
  await openSettingsFromTray();
  log(tr`設定ファイル: ${state.configPath}`, 'info');
}

/** The last answer that had a newer version. */
let newest = null;
let updates = null;

/** Asks before a restart when a WIP picture that was not written to a file is still there: it ends with the app. */
async function mayLosePicture() {
  if (!await backend.wipPictureKept()) return true;
  return askConfirm(tr('書き出していない画像'), tr('WIP画像に、書き出していない画像があります。Pattyを再起動すると画像は失われます'), tr('再起動'));
}

function theUpdateWindow() {
  updates ??= updateWindow($('#update-modal'), {
    start: (attempt, version) => backend.startUpdate(attempt, version),
    cancel: attempt => { backend.cancelUpdate(attempt).catch(e => console.warn('could not cancel the download:', e)); },
    install: attempt => backend.installUpdate(attempt),
    mayRestart: mayLosePicture,
    openPage: async () => {
      try { await backend.openReleaseUrl(newest.url); } catch (err) { toast(String(err)); }
    },
  });
  return updates;
}

function openUpdateWindow() {
  stopRecording();
  if (newest) theUpdateWindow().open(newest.latest);
}

/** The tray's 「最新バージョンに更新」. Waits for the version when this page has just been loaded. */
async function openUpdateFromTray() {
  if (!newest) return;
  try {
    if (await tauri.core.invoke('take_open_update')) openUpdateWindow();
  } catch (e) {
    toast(String(e));
  }
}

/** Marks the settings button and fills in the line in the settings when there is a newer version. */
function showUpdateInfo(info) {
  const found = Boolean(info.hasUpdate && info.latest);
  const btn = $('#settings-btn');
  btn?.classList.toggle('has-update', found);
  btn?.setAttribute('aria-label', found ? tr('設定 (最新バージョンがあります)') : tr('設定'));
  const statusEl = $('#settings-update-status');
  if (!found || !statusEl) return;
  newest = info;
  const msg = document.createElement('span');
  msg.textContent = tr`最新バージョン ${info.latest}`;
  const openBtn = document.createElement('button');
  openBtn.type = 'button';
  openBtn.className = 'btn-tonal small-btn';
  openBtn.textContent = tr('最新バージョンに更新');
  openBtn.addEventListener('click', openUpdateWindow);
  statusEl.className = 'settings-update-status has-update';
  statusEl.replaceChildren(msg, openBtn);
  statusEl.hidden = false;
}

/** Tells the app how far the page has come; without 'drawn' in time it loads the page again. */
function reportPageStep(step) {
  tauri?.core.invoke('page_step', { step }).catch(e => console.warn('page_step failed:', e));
}

main().catch(e => {
  reportPageStep('drawn');
  console.error(e);
  const msg = tr`起動できませんでした: ${e?.message ?? String(e)}`;
  log(msg, 'error');
  toast(msg);
  const logbox = $('#logbox');
  if (logbox) logbox.hidden = false;
});
