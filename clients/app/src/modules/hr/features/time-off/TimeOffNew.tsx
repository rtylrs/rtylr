import React from 'react';
import LeaveRequestForm from '../leave/LeaveRequestForm';

// Leave is the canonical leave system; /hr/time-off/new renders the same form.
const TimeOffNew: React.FC = () => <LeaveRequestForm />;

export default TimeOffNew;
