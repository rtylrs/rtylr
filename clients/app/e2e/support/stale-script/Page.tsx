import React from 'react';
import './page.css';
import { greeting } from './shared';

export default function Page(): React.JSX.Element {
  return <h1>{greeting}</h1>;
}
