export function readXsrfToken(): string | null {
    const match = document.cookie.match(/(?:^|;\s*)XSRF-TOKEN=([^;]+)/u);
    return match ? decodeURIComponent(match[1]) : null;
}

export function jsonHeaders(): Record<string, string> {
    const headers: Record<string, string> = {
        'Content-Type': 'application/json',
        Accept: 'application/json',
    };
    const token = readXsrfToken();
    if (token) {
        headers['X-XSRF-TOKEN'] = token;
    }
    return headers;
}

export async function readErrorCode(response: Response): Promise<string | undefined> {
    try {
        const payload = (await response.json()) as { errors?: Record<string, string | string[]> };
        const first = Object.values(payload.errors ?? {})[0];
        return Array.isArray(first) ? first[0] : first;
    } catch {
        return undefined;
    }
}
