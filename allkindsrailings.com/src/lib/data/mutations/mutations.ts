import {sendFormMessage} from "@/lib/api/client.ts";

export interface Attachment {
    filename: string;
    contentType: string;
    /** Base64, without the "data:...;base64," prefix. */
    content: string;
}

export interface FieldSubmission {
    fieldId: string;
    fieldName: string;
    fieldType: 'text' | 'email' | 'tel' | 'date' | 'textarea' | 'dropdown' | 'radio' | 'checkbox' | 'file' | 'range' | 'painting';
    section?: string;
    value: string | boolean | string[] | Attachment[];
}

export interface SubmissionInput {
    formId: string;
    formTitle?: string;
    payload: { fields: FieldSubmission[] };
    metadata: {
        userAgent: string;
        submittedAt: string;
        submissionAttempt: number;
        referrer?: string;
    };
}

/**
 * Send a contact, commission or inquiry form to the content server, which saves it
 * for the dashboard's Messages page (files included). Nothing is emailed.
 * Resolves `{ success: true }`; throws if the server refused it.
 */
export async function submitForm({data}: {data: SubmissionInput}): Promise<{success: true}> {
    await sendFormMessage(data);
    return {success: true};
}
