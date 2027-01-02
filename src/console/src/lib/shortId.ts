const UUID = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i;

/**
 * A short form of an id, for when there is no name to show. A Forge id
 * begins with the time it was made, so ids made together begin the same:
 * this shows the end. Other long ids (containers, images) keep their first
 * 12 characters, as Docker shows them.
 */
export const shortId = (id: string): string => (UUID.test(id) ? `…${id.slice(-8)}` : id.length > 12 ? id.slice(0, 12) : id);
