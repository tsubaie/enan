// NOTES-B27: the two built-in templates a note can start from. Each section is a `##` heading over
// its starter line: an `@` cue for attendees, a plain bullet elsewhere, and a checklist for a
// one-on-one's talking points.
const sections = (items: [string, string][]) =>
    items.map(([heading, starter]) => `## ${heading}\n${starter}`).join('\n\n');

export const templates = [
    {
        id: 'meeting',
        label: 'templateMeeting',
        body: {
            en: sections([
                ['Attendees', '@'],
                ['Agenda', '- '],
                ['Discussion', '- '],
                ['Decisions', '- '],
                ['Actions', '- '],
                ['Open questions', '- '],
            ]),
            ar: sections([
                ['الحضور', '@'],
                ['جدول الأعمال', '- '],
                ['النقاش', '- '],
                ['القرارات', '- '],
                ['الإجراءات', '- '],
                ['أسئلة مفتوحة', '- '],
            ]),
        },
    },
    {
        id: 'one_on_one',
        label: 'templateOneOnOne',
        body: {
            en: sections([
                ['Objective', ''],
                ['Talking points', '- [ ] '],
                ['Their updates', '- '],
                ['Feedback', '- '],
                ['Agreed actions', '- '],
                ['Next time', '- '],
            ]),
            ar: sections([
                ['الهدف', ''],
                ['نقاط الحديث', '- [ ] '],
                ['مستجداتهم', '- '],
                ['ملاحظات', '- '],
                ['الإجراءات المتفق عليها', '- '],
                ['المرة القادمة', '- '],
            ]),
        },
    },
] as const;

/** The template's body in the reader's language, falling back to English. */
export function templateBody(id: string, locale: string): string {
    const template = templates.find((other) => other.id === id);

    return template ? template.body[locale.startsWith('ar') ? 'ar' : 'en'] : '';
}
