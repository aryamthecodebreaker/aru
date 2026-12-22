import { createStore } from "../lib/store";

/** Open from anywhere (Settings has "Show the tour again"). */
export const tourOpen = createStore(false);

export const TOUR_DONE = "tour.done";
